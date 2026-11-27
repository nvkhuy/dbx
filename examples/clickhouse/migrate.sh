#!/bin/sh
# Production-style versioned migration & RBAC bootstrap runner for ClickHouse.
set -eu

CH_USER="${CLICKHOUSE_USER:-dbx_admin}"
CH_PASS="${CLICKHOUSE_PASSWORD:-DbxChAdmin_2026}"
CH_RO_USER="${CLICKHOUSE_READONLY_USER:-dbx_readonly}"
CH_RO_PASS="${CLICKHOUSE_READONLY_PASSWORD:-DbxChRead_2026}"
MIGRATIONS_DIR="${MIGRATIONS_DIR:-/opt/dbx/migrations}"
SEEDS_DIR="${SEEDS_DIR:-/opt/dbx/seeds}"
APPLY_SEEDS="${APPLY_SEEDS:-0}"

ch_exec() {
  clickhouse-client --user "$CH_USER" --password "$CH_PASS" --multiquery "$@"
}

echo "[clickhouse] Ensuring analytics database and schema_migrations table exist..."
ch_exec --query "
CREATE DATABASE IF NOT EXISTS analytics;
CREATE TABLE IF NOT EXISTS analytics.schema_migrations
(
    version    String,
    checksum   String,
    applied_at DateTime64(3, 'UTC') DEFAULT now64(3)
)
ENGINE = ReplacingMergeTree(applied_at)
ORDER BY version;
"

for file in "$MIGRATIONS_DIR"/*.sql; do
  [ -e "$file" ] || continue
  version="$(basename "$file")"
  checksum="$(sha256sum "$file" | awk '{print $1}')"
  existing="$(ch_exec --query "SELECT checksum FROM analytics.schema_migrations FINAL WHERE version = '$version' LIMIT 1" | tr -d '[:space:]')"

  if [ -n "$existing" ]; then
    if [ "$existing" != "$checksum" ]; then
      echo "[clickhouse] ERROR: Checksum mismatch for already-applied migration $version" >&2
      exit 1
    fi
    echo "[clickhouse] Skipping already-applied migration: $version"
    continue
  fi

  echo "[clickhouse] Applying migration: $version"
  ch_exec --queries-file "$file"
  ch_exec --query "INSERT INTO analytics.schema_migrations (version, checksum) VALUES ('$version', '$checksum');"
done

echo "[clickhouse] Ensuring least-privilege read-only analyst user ($CH_RO_USER)..."
ch_exec --query "
CREATE USER IF NOT EXISTS ${CH_RO_USER} IDENTIFIED WITH sha256_password BY '${CH_RO_PASS}' SETTINGS readonly = 1;
ALTER USER ${CH_RO_USER} IDENTIFIED WITH sha256_password BY '${CH_RO_PASS}' SETTINGS readonly = 1;
GRANT SELECT ON analytics.* TO ${CH_RO_USER};
"

if [ "$APPLY_SEEDS" = "1" ]; then
  row_count="$(ch_exec --query "SELECT count() FROM analytics.order_metrics" | tr -d '[:space:]')"
  if [ "$row_count" = "0" ]; then
    for seed in "$SEEDS_DIR"/*.sql; do
      [ -e "$seed" ] || continue
      echo "[clickhouse] Applying seed: $(basename "$seed")"
      ch_exec --queries-file "$seed"
    done
  else
    echo "[clickhouse] Seed data already present ($row_count rows in analytics.order_metrics); skipping."
  fi
fi

echo "[clickhouse] Done."
