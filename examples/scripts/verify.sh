#!/usr/bin/env bash
# End-to-end health, authentication, schema, and seed data verification for all 7 datastores.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
EXAMPLES_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
COMPOSE=(docker compose --file "${EXAMPLES_DIR}/docker-compose.yml")

if [ -f "${EXAMPLES_DIR}/.env" ]; then
  set -a
  # shellcheck disable=SC1091
  . "${EXAMPLES_DIR}/.env"
  set +a
fi

POSTGRES_USER="${POSTGRES_USER:-dbx_admin}"
POSTGRES_DB="${POSTGRES_DB:-shopflow}"
POSTGRES_READONLY_USER="${POSTGRES_READONLY_USER:-dbx_readonly}"
POSTGRES_READONLY_PASSWORD="${POSTGRES_READONLY_PASSWORD:-DbxPgRead_2026}"

CLICKHOUSE_USER="${CLICKHOUSE_USER:-dbx_admin}"
CLICKHOUSE_PASSWORD="${CLICKHOUSE_PASSWORD:-DbxChAdmin_2026}"
CLICKHOUSE_READONLY_USER="${CLICKHOUSE_READONLY_USER:-dbx_readonly}"
CLICKHOUSE_READONLY_PASSWORD="${CLICKHOUSE_READONLY_PASSWORD:-DbxChRead_2026}"

REDIS_PASSWORD="${REDIS_PASSWORD:-DbxRedisAdmin_2026}"
REDIS_READONLY_USER="${REDIS_READONLY_USER:-dbx_readonly}"
REDIS_READONLY_PASSWORD="${REDIS_READONLY_PASSWORD:-DbxRedisRead_2026}"

MONGO_INITDB_ROOT_USERNAME="${MONGO_INITDB_ROOT_USERNAME:-dbx_admin}"
MONGO_INITDB_ROOT_PASSWORD="${MONGO_INITDB_ROOT_PASSWORD:-DbxMongoAdmin_2026}"
MONGO_APP_DB="${MONGO_APP_DB:-shopflow}"
MONGO_READONLY_USER="${MONGO_READONLY_USER:-dbx_readonly}"
MONGO_READONLY_PASSWORD="${MONGO_READONLY_PASSWORD:-DbxMongoRead_2026}"

ELASTIC_USER="${ELASTIC_USER:-elastic}"
ELASTIC_PASSWORD="${ELASTIC_PASSWORD:-DbxEsAdmin_2026}"
ELASTIC_READONLY_USER="${ELASTIC_READONLY_USER:-dbx_readonly}"
ELASTIC_READONLY_PASSWORD="${ELASTIC_READONLY_PASSWORD:-DbxEsRead_2026}"

RABBITMQ_DEFAULT_USER="${RABBITMQ_DEFAULT_USER:-dbx_admin}"
RABBITMQ_DEFAULT_PASS="${RABBITMQ_DEFAULT_PASS:-DbxMqAdmin_2026}"

TARGET="${1:-all}"
FAILURES=0

pass() { printf '  [PASS] %s\n' "$1"; }
fail() { printf '  [FAIL] %s\n' "$1" >&2; FAILURES=$((FAILURES + 1)); }

check_postgres() {
  echo "Checking PostgreSQL..."
  local orders_count migrations_count ro_check
  orders_count="$("${COMPOSE[@]}" exec -T postgres psql -U "$POSTGRES_USER" -d "$POSTGRES_DB" -tAc "SELECT COUNT(*) FROM core.orders;" | tr -d '[:space:]')" || orders_count="0"
  migrations_count="$("${COMPOSE[@]}" exec -T postgres psql -U "$POSTGRES_USER" -d "$POSTGRES_DB" -tAc "SELECT COUNT(*) FROM public.schema_migrations;" | tr -d '[:space:]')" || migrations_count="0"
  ro_check="$("${COMPOSE[@]}" exec -T -e PGPASSWORD="$POSTGRES_READONLY_PASSWORD" postgres psql -U "$POSTGRES_READONLY_USER" -d "$POSTGRES_DB" -tAc "SELECT COUNT(*) FROM core.v_order_summary;" | tr -d '[:space:]')" || ro_check="0"

  if [ "${migrations_count:-0}" -ge 3 ] && [ "${orders_count:-0}" -ge 6 ] && [ "${ro_check:-0}" -ge 6 ]; then
    pass "PostgreSQL ready (migrations=${migrations_count}, orders=${orders_count}, readonly_view_rows=${ro_check})"
  else
    fail "PostgreSQL check failed (migrations=${migrations_count}, orders=${orders_count}, readonly_view_rows=${ro_check})"
  fi
}

check_clickhouse() {
  echo "Checking ClickHouse..."
  local events_count mv_count ro_count
  events_count="$("${COMPOSE[@]}" exec -T clickhouse clickhouse-client --user "$CLICKHOUSE_USER" --password "$CLICKHOUSE_PASSWORD" --query "SELECT count() FROM analytics.page_events" | tr -d '[:space:]')" || events_count="0"
  mv_count="$("${COMPOSE[@]}" exec -T clickhouse clickhouse-client --user "$CLICKHOUSE_USER" --password "$CLICKHOUSE_PASSWORD" --query "SELECT count() FROM analytics.daily_revenue_agg" | tr -d '[:space:]')" || mv_count="0"
  ro_count="$("${COMPOSE[@]}" exec -T clickhouse clickhouse-client --user "$CLICKHOUSE_READONLY_USER" --password "$CLICKHOUSE_READONLY_PASSWORD" --query "SELECT count() FROM analytics.v_conversion_funnel" | tr -d '[:space:]')" || ro_count="0"

  if [ "${events_count:-0}" -ge 12 ] && [ "${mv_count:-0}" -ge 1 ] && [ "${ro_count:-0}" -ge 1 ]; then
    pass "ClickHouse ready (page_events=${events_count}, daily_revenue_agg=${mv_count}, readonly_funnel_rows=${ro_count})"
  else
    fail "ClickHouse check failed (page_events=${events_count}, daily_revenue_agg=${mv_count}, readonly_funnel_rows=${ro_count})"
  fi
}

check_redis() {
  echo "Checking Redis..."
  local db0_keys stream_len ro_ping
  db0_keys="$("${COMPOSE[@]}" exec -T redis redis-cli -a "$REDIS_PASSWORD" --no-auth-warning -n 0 DBSIZE | awk '{print $NF}' | tr -d '[:space:]')" || db0_keys="0"
  stream_len="$("${COMPOSE[@]}" exec -T redis redis-cli -a "$REDIS_PASSWORD" --no-auth-warning -n 2 XLEN stream:order_events | tr -d '[:space:]')" || stream_len="0"
  ro_ping="$("${COMPOSE[@]}" exec -T redis redis-cli --user "$REDIS_READONLY_USER" --pass "$REDIS_READONLY_PASSWORD" --no-auth-warning PING | tr -d '[:space:]')" || ro_ping=""

  if [ "${db0_keys:-0}" -ge 10 ] && [ "${stream_len:-0}" -ge 4 ] && [ "$ro_ping" = "PONG" ]; then
    pass "Redis ready (db0_keys=${db0_keys}, stream_entries=${stream_len}, readonly_acl=OK)"
  else
    fail "Redis check failed (db0_keys=${db0_keys}, stream_entries=${stream_len}, readonly_ping=${ro_ping})"
  fi
}

check_mongodb() {
  echo "Checking MongoDB..."
  local products_count migrations_count ro_count
  products_count="$("${COMPOSE[@]}" exec -T mongodb mongosh --quiet -u "$MONGO_INITDB_ROOT_USERNAME" -p "$MONGO_INITDB_ROOT_PASSWORD" --authenticationDatabase admin --eval "db.getSiblingDB('${MONGO_APP_DB}').catalog_products.countDocuments()" | tail -n 1 | tr -d '[:space:]')" || products_count="0"
  migrations_count="$("${COMPOSE[@]}" exec -T mongodb mongosh --quiet -u "$MONGO_INITDB_ROOT_USERNAME" -p "$MONGO_INITDB_ROOT_PASSWORD" --authenticationDatabase admin --eval "db.getSiblingDB('${MONGO_APP_DB}').schema_migrations.countDocuments()" | tail -n 1 | tr -d '[:space:]')" || migrations_count="0"
  ro_count="$("${COMPOSE[@]}" exec -T mongodb mongosh --quiet -u "$MONGO_READONLY_USER" -p "$MONGO_READONLY_PASSWORD" --authenticationDatabase "$MONGO_APP_DB" "$MONGO_APP_DB" --eval "db.order_snapshots.countDocuments()" | tail -n 1 | tr -d '[:space:]')" || ro_count="0"

  if [ "${products_count:-0}" -ge 5 ] && [ "${migrations_count:-0}" -ge 2 ] && [ "${ro_count:-0}" -ge 2 ]; then
    pass "MongoDB ready (catalog_products=${products_count}, migrations=${migrations_count}, readonly_orders=${ro_count})"
  else
    fail "MongoDB check failed (catalog_products=${products_count}, migrations=${migrations_count}, readonly_orders=${ro_count})"
  fi
}

check_elasticsearch() {
  echo "Checking Elasticsearch..."
  local products_count ro_status
  products_count="$("${COMPOSE[@]}" exec -T elasticsearch curl -fsS -u "${ELASTIC_USER}:${ELASTIC_PASSWORD}" "http://127.0.0.1:9200/products/_count" | sed -n 's/.*"count":\([0-9]*\).*/\1/p')" || products_count="0"
  ro_status="$("${COMPOSE[@]}" exec -T elasticsearch curl -sS -o /dev/null -w '%{http_code}' -u "${ELASTIC_READONLY_USER}:${ELASTIC_READONLY_PASSWORD}" "http://127.0.0.1:9200/orders/_search?size=1")" || ro_status="000"

  if [ "${products_count:-0}" -ge 6 ] && [ "$ro_status" = "200" ]; then
    pass "Elasticsearch ready (products_alias_docs=${products_count}, readonly_auth_http=${ro_status})"
  else
    fail "Elasticsearch check failed (products_alias_docs=${products_count}, readonly_auth_http=${ro_status})"
  fi
}

check_kafka() {
  echo "Checking Apache Kafka..."
  local topic_count group_count
  topic_count="$("${COMPOSE[@]}" exec -T kafka /opt/kafka/bin/kafka-topics.sh --bootstrap-server 127.0.0.1:29092 --command-config /etc/kafka/client.properties --list | grep -cE '^(orders|payments|inventory|notifications)\.' || true)"
  group_count="$("${COMPOSE[@]}" exec -T kafka /opt/kafka/bin/kafka-consumer-groups.sh --bootstrap-server 127.0.0.1:29092 --command-config /etc/kafka/client.properties --list | grep -cE '^(order-processor-group|analytics-sink-group)$' || true)"

  if [ "${topic_count:-0}" -ge 5 ] && [ "${group_count:-0}" -ge 2 ]; then
    pass "Kafka ready (domain_topics=${topic_count}, consumer_groups=${group_count}, auth=SASL_PLAINTEXT)"
  else
    fail "Kafka check failed (domain_topics=${topic_count}, consumer_groups=${group_count})"
  fi
}

check_rabbitmq() {
  echo "Checking RabbitMQ..."
  local queue_hits ro_status
  queue_hits="$("${COMPOSE[@]}" exec -T rabbitmq python3 -c "
import base64, json, urllib.request
auth = base64.b64encode(b'${RABBITMQ_DEFAULT_USER}:${RABBITMQ_DEFAULT_PASS}').decode()
req = urllib.request.Request('http://127.0.0.1:15672/api/queues/shopflow', headers={'Authorization': 'Basic ' + auth})
with urllib.request.urlopen(req, timeout=10) as r:
    names = {q['name'] for q in json.loads(r.read().decode())}
expected = {'orders.created','orders.fulfillment','orders.dlq','payments.process','notifications.email','notifications.sms'}
print(len(names & expected))
" 2>/dev/null | tr -d '[:space:]')" || queue_hits="0"

  ro_status="$("${COMPOSE[@]}" exec -T rabbitmq python3 -c "
import base64, urllib.request
auth = base64.b64encode(b'${RABBITMQ_READONLY_USER:-dbx_readonly}:${RABBITMQ_READONLY_PASSWORD:-DbxMqRead_2026}').decode()
req = urllib.request.Request('http://127.0.0.1:15672/api/queues/shopflow', headers={'Authorization': 'Basic ' + auth})
with urllib.request.urlopen(req, timeout=10) as r:
    print(r.status)
" 2>/dev/null | tr -d '[:space:]')" || ro_status="000"

  if [ "${queue_hits:-0}" -ge 6 ] && [ "$ro_status" = "200" ]; then
    pass "RabbitMQ ready (vhost=shopflow, queues=${queue_hits}, readonly_api_http=${ro_status})"
  else
    fail "RabbitMQ check failed (vhost=shopflow, matched_queues=${queue_hits}, readonly_api_http=${ro_status})"
  fi
}

case "$TARGET" in
  all)
    check_postgres
    check_clickhouse
    check_redis
    check_mongodb
    check_elasticsearch
    check_kafka
    check_rabbitmq
    ;;
  postgres)      check_postgres ;;
  clickhouse)    check_clickhouse ;;
  redis)         check_redis ;;
  mongodb)       check_mongodb ;;
  elasticsearch) check_elasticsearch ;;
  kafka)         check_kafka ;;
  rabbitmq)      check_rabbitmq ;;
  *)
    echo "Unknown datastore: $TARGET" >&2
    echo "Valid targets: all, postgres, clickhouse, redis, mongodb, elasticsearch, kafka, rabbitmq" >&2
    exit 1
    ;;
esac

if [ "$FAILURES" -gt 0 ]; then
  echo ""
  echo "Verification finished with $FAILURES failure(s)." >&2
  exit 1
fi

echo ""
echo "All requested datastore checks passed."
