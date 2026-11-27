#!/bin/sh
# Production-style versioned migration runner for MongoDB (tracks schema_migrations collection).
set -eu

MONGO_ROOT_USER="${MONGO_INITDB_ROOT_USERNAME:-dbx_admin}"
MONGO_ROOT_PASS="${MONGO_INITDB_ROOT_PASSWORD:-DbxMongoAdmin_2026}"
MONGO_APP_DB="${MONGO_APP_DB:-shopflow}"
MIGRATIONS_DIR="${MIGRATIONS_DIR:-/opt/dbx/migrations}"
SEEDS_DIR="${SEEDS_DIR:-/opt/dbx/seeds}"
INIT_DIR="${INIT_DIR:-/opt/dbx/init}"
APPLY_SEEDS="${APPLY_SEEDS:-0}"

mongosh_exec() {
  mongosh --quiet \
    --host 127.0.0.1 \
    --port 27017 \
    --username "$MONGO_ROOT_USER" \
    --password "$MONGO_ROOT_PASS" \
    --authenticationDatabase admin \
    "$@"
}

echo "[mongodb] Ensuring scoped application and read-only users..."
mongosh_exec "$INIT_DIR/00_bootstrap_users.js"

echo "[mongodb] Ensuring schema_migrations index exists..."
mongosh_exec --eval "db.getSiblingDB('${MONGO_APP_DB}').schema_migrations.createIndex({ version: 1 }, { unique: true });" >/dev/null

for file in "$MIGRATIONS_DIR"/*.js; do
  [ -e "$file" ] || continue
  version="$(basename "$file")"
  checksum="$(sha256sum "$file" | awk '{print $1}')"
  existing="$(mongosh_exec --eval "const d = db.getSiblingDB('${MONGO_APP_DB}').schema_migrations.findOne({ version: '${version}' }); print(d ? d.checksum : '');" | tail -n 1 | tr -d '[:space:]')"

  if [ -n "$existing" ]; then
    if [ "$existing" != "$checksum" ]; then
      echo "[mongodb] ERROR: Checksum mismatch for already-applied migration $version" >&2
      exit 1
    fi
    echo "[mongodb] Skipping already-applied migration: $version"
    continue
  fi

  echo "[mongodb] Applying migration: $version"
  mongosh_exec "$file"
  mongosh_exec --eval "db.getSiblingDB('${MONGO_APP_DB}').schema_migrations.insertOne({ version: '${version}', checksum: '${checksum}', appliedAt: new Date() });" >/dev/null
done

if [ "$APPLY_SEEDS" = "1" ]; then
  for seed in "$SEEDS_DIR"/*.js; do
    [ -e "$seed" ] || continue
    echo "[mongodb] Applying seed: $(basename "$seed")"
    mongosh_exec "$seed"
  done
fi

echo "[mongodb] Done."
