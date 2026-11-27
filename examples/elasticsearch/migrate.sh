#!/bin/sh
# Production-style Elasticsearch index template, versioned index, alias, RBAC, and bulk seed runner.
set -eu

ES_URL="${ES_URL:-http://127.0.0.1:9200}"
ES_USER="${ELASTIC_USER:-elastic}"
ES_PASS="${ELASTIC_PASSWORD:-DbxEsAdmin_2026}"
ES_RO_USER="${ELASTIC_READONLY_USER:-dbx_readonly}"
ES_RO_PASS="${ELASTIC_READONLY_PASSWORD:-DbxEsRead_2026}"
MIGRATIONS_DIR="${MIGRATIONS_DIR:-/opt/dbx/migrations}"
SEEDS_DIR="${SEEDS_DIR:-/opt/dbx/seeds}"
APPLY_SEEDS="${APPLY_SEEDS:-0}"

es_curl() {
  curl -fsS -u "${ES_USER}:${ES_PASS}" "$@"
}

es_status() {
  curl -sS -o /dev/null -w '%{http_code}' -u "${ES_USER}:${ES_PASS}" "$@"
}

echo "[elasticsearch] Ensuring schema_migrations tracking index..."
if [ "$(es_status -I "${ES_URL}/schema_migrations")" = "404" ]; then
  es_curl -X PUT "${ES_URL}/schema_migrations" \
    -H 'Content-Type: application/json' \
    -d '{"settings":{"number_of_shards":1,"number_of_replicas":0},"mappings":{"properties":{"version":{"type":"keyword"},"applied_at":{"type":"date"}}}}' >/dev/null
fi

echo "[elasticsearch] Applying index template shopflow-logs-template..."
es_curl -X PUT "${ES_URL}/_index_template/shopflow-logs-template" \
  -H 'Content-Type: application/json' \
  --data-binary "@${MIGRATIONS_DIR}/001_logs_index_template.json" >/dev/null

ensure_index() {
  index_name="$1"
  mapping_file="$2"
  if [ "$(es_status -I "${ES_URL}/${index_name}")" = "404" ]; then
    echo "[elasticsearch] Creating index ${index_name}..."
    es_curl -X PUT "${ES_URL}/${index_name}" \
      -H 'Content-Type: application/json' \
      --data-binary "@${mapping_file}" >/dev/null
    es_curl -X PUT "${ES_URL}/schema_migrations/_doc/${index_name}" \
      -H 'Content-Type: application/json' \
      -d "{\"version\":\"${index_name}\",\"applied_at\":\"$(date -u +%Y-%m-%dT%H:%M:%SZ)\"}" >/dev/null
  else
    echo "[elasticsearch] Index ${index_name} already exists; skipping."
  fi
}

ensure_index "products_v1" "${MIGRATIONS_DIR}/002_products_v1.json"
ensure_index "orders_v1" "${MIGRATIONS_DIR}/003_orders_v1.json"

if [ "$(es_status -I "${ES_URL}/app_logs_2026_11")" = "404" ]; then
  echo "[elasticsearch] Creating time-based index app_logs_2026_11 with alias app_logs..."
  es_curl -X PUT "${ES_URL}/app_logs_2026_11" \
    -H 'Content-Type: application/json' \
    -d '{"aliases":{"app_logs":{}}}' >/dev/null
  es_curl -X PUT "${ES_URL}/schema_migrations/_doc/app_logs_2026_11" \
    -H 'Content-Type: application/json' \
    -d "{\"version\":\"app_logs_2026_11\",\"applied_at\":\"$(date -u +%Y-%m-%dT%H:%M:%SZ)\"}" >/dev/null
fi

echo "[elasticsearch] Creating least-privilege read-only role and user (${ES_RO_USER})..."
es_curl -X PUT "${ES_URL}/_security/role/shopflow_readonly" \
  -H 'Content-Type: application/json' \
  -d '{"cluster":["monitor"],"indices":[{"names":["products*","orders*","app_logs*","schema_migrations"],"privileges":["read","view_index_metadata"]}]}' >/dev/null

es_curl -X POST "${ES_URL}/_security/user/${ES_RO_USER}" \
  -H 'Content-Type: application/json' \
  -d "{\"password\":\"${ES_RO_PASS}\",\"roles\":[\"shopflow_readonly\"],\"full_name\":\"DBX Read-Only Analyst\"}" >/dev/null

if [ "$APPLY_SEEDS" = "1" ]; then
  for seed in "$SEEDS_DIR"/*.ndjson; do
    [ -e "$seed" ] || continue
    echo "[elasticsearch] Bulk indexing seed: $(basename "$seed")"
    es_curl -X POST "${ES_URL}/_bulk?refresh=true" \
      -H 'Content-Type: application/x-ndjson' \
      --data-binary "@${seed}" >/dev/null
  done
fi

echo "[elasticsearch] Done."
