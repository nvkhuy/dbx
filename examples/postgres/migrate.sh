#!/bin/sh
# Production-style versioned SQL migration runner for PostgreSQL.
# Tracks applied migrations and SHA-256 checksums in public.schema_migrations.
set -eu

PG_USER="${POSTGRES_USER:-dbx_admin}"
PG_DB="${POSTGRES_DB:-shopflow}"
PG_APP_USER="${POSTGRES_APP_USER:-dbx_app}"
PG_APP_PASSWORD="${POSTGRES_APP_PASSWORD:-DbxPgApp_2026}"
PG_RO_USER="${POSTGRES_READONLY_USER:-dbx_readonly}"
PG_RO_PASSWORD="${POSTGRES_READONLY_PASSWORD:-DbxPgRead_2026}"
MIGRATIONS_DIR="${MIGRATIONS_DIR:-/opt/dbx/migrations}"
SEEDS_DIR="${SEEDS_DIR:-/opt/dbx/seeds}"
APPLY_SEEDS="${APPLY_SEEDS:-0}"

psql_exec() {
  psql -v ON_ERROR_STOP=1 --username "$PG_USER" --dbname "$PG_DB" "$@"
}

echo "[postgres] Ensuring schema_migrations tracking table exists..."
psql_exec <<'SQL'
CREATE TABLE IF NOT EXISTS public.schema_migrations (
    version      TEXT PRIMARY KEY,
    checksum     TEXT NOT NULL,
    applied_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
SQL

echo "[postgres] Ensuring least-privilege application and read-only roles exist..."
psql_exec \
  -v app_user="$PG_APP_USER" \
  -v app_pass="$PG_APP_PASSWORD" \
  -v ro_user="$PG_RO_USER" \
  -v ro_pass="$PG_RO_PASSWORD" <<'SQL'
SELECT format('CREATE ROLE %I LOGIN PASSWORD %L', :'app_user', :'app_pass')
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = :'app_user') \gexec

SELECT format('ALTER ROLE %I WITH PASSWORD %L', :'app_user', :'app_pass') \gexec

SELECT format('CREATE ROLE %I LOGIN PASSWORD %L', :'ro_user', :'ro_pass')
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = :'ro_user') \gexec

SELECT format('ALTER ROLE %I WITH PASSWORD %L', :'ro_user', :'ro_pass') \gexec
SQL

for file in "$MIGRATIONS_DIR"/*.sql; do
  [ -e "$file" ] || continue
  version="$(basename "$file")"
  checksum="$(sha256sum "$file" | awk '{print $1}')"
  existing="$(psql_exec -tAc "SELECT checksum FROM public.schema_migrations WHERE version = '$version'")"

  if [ -n "$existing" ]; then
    if [ "$existing" != "$checksum" ]; then
      echo "[postgres] ERROR: Checksum mismatch for already-applied migration $version" >&2
      exit 1
    fi
    echo "[postgres] Skipping already-applied migration: $version"
    continue
  fi

  echo "[postgres] Applying migration: $version"
  psql_exec -f "$file"
  psql_exec -c "INSERT INTO public.schema_migrations (version, checksum) VALUES ('$version', '$checksum');"
done

echo "[postgres] Syncing schema grants for $PG_APP_USER and $PG_RO_USER..."
psql_exec \
  -v app_user="$PG_APP_USER" \
  -v ro_user="$PG_RO_USER" \
  -v db_name="$PG_DB" <<'SQL'
GRANT CONNECT ON DATABASE :"db_name" TO :"app_user", :"ro_user";

GRANT USAGE ON SCHEMA core, billing, audit, public TO :"app_user", :"ro_user";

GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA core, billing, audit TO :"app_user";
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA core, billing, audit TO :"app_user";
ALTER DEFAULT PRIVILEGES IN SCHEMA core GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO :"app_user";
ALTER DEFAULT PRIVILEGES IN SCHEMA billing GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO :"app_user";
ALTER DEFAULT PRIVILEGES IN SCHEMA audit GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO :"app_user";

GRANT SELECT ON ALL TABLES IN SCHEMA core, billing, audit, public TO :"ro_user";
ALTER DEFAULT PRIVILEGES IN SCHEMA core GRANT SELECT ON TABLES TO :"ro_user";
ALTER DEFAULT PRIVILEGES IN SCHEMA billing GRANT SELECT ON TABLES TO :"ro_user";
ALTER DEFAULT PRIVILEGES IN SCHEMA audit GRANT SELECT ON TABLES TO :"ro_user";
SQL

if [ "$APPLY_SEEDS" = "1" ]; then
  for seed in "$SEEDS_DIR"/*.sql; do
    [ -e "$seed" ] || continue
    echo "[postgres] Applying seed: $(basename "$seed")"
    psql_exec -f "$seed"
  done
fi

echo "[postgres] Done."
