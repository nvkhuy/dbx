#!/bin/sh
# Idempotent Redis ACL setup and multi-type seed data loader for DBX testing.
set -eu

REDIS_HOST="${REDIS_HOST:-redis}"
REDIS_PORT="${REDIS_PORT:-6379}"
REDIS_PASSWORD="${REDIS_PASSWORD:-DbxRedisAdmin_2026}"
REDIS_ADMIN_USER="${REDIS_ADMIN_USER:-dbx_admin}"
REDIS_ADMIN_PASSWORD="${REDIS_ADMIN_PASSWORD:-$REDIS_PASSWORD}"
REDIS_RO_USER="${REDIS_READONLY_USER:-dbx_readonly}"
REDIS_RO_PASSWORD="${REDIS_READONLY_PASSWORD:-DbxRedisRead_2026}"

rc() {
  redis-cli -h "$REDIS_HOST" -p "$REDIS_PORT" -a "$REDIS_PASSWORD" --no-auth-warning "$@"
}

echo "[redis] Configuring ACL users ($REDIS_ADMIN_USER, $REDIS_RO_USER)..."
rc ACL SETUSER "$REDIS_ADMIN_USER" on ">$REDIS_ADMIN_PASSWORD" "~*" "&*" "+@all" >/dev/null
rc ACL SETUSER "$REDIS_RO_USER" on ">$REDIS_RO_PASSWORD" "~*" "+@read" "+ping" "+info" "+dbsize" "+select" "+scan" "+type" "+ttl" "+pttl" "+memory" >/dev/null

echo "[redis] Seeding DB 0 (application cache, hashes, lists, sets, sorted sets)..."
rc -n 0 SET app:config:feature_flags '{"checkout_v2":true,"search_semantic":true,"maintenance_mode":false,"max_cart_items":25}' >/dev/null
rc -n 0 SET cache:product:SF-KB-PRO-01 '{"sku":"SF-KB-PRO-01","name":"Tactile Mechanical Keyboard 75%","price_cents":18900,"in_stock":true}' EX 3600 >/dev/null
rc -n 0 SET cache:product:SF-HD-ANC-02 '{"sku":"SF-HD-ANC-02","name":"Studio ANC Wireless Headphones","price_cents":32900,"in_stock":true}' EX 3600 >/dev/null
rc -n 0 SET metrics:orders:today 42 >/dev/null

rc -n 0 HSET cart:cust_1001 SF-KB-PRO-01 1 SF-MS-ERG-05 2 currency USD updated_at "2026-11-27T10:15:00Z" >/dev/null
rc -n 0 EXPIRE cart:cust_1001 86400 >/dev/null
rc -n 0 HSET product:stats:SF-KB-PRO-01 views 1842 purchases 129 rating 4.85 stock 42 >/dev/null
rc -n 0 HSET product:stats:SF-MT-4K-06 views 930 purchases 47 rating 4.92 stock 14 >/dev/null

rc -n 0 DEL queue:email:pending recent:viewed:cust_1001 >/dev/null
rc -n 0 RPUSH queue:email:pending \
  '{"template":"order_confirmed","to":"alice.chen@shopflow.local","order":"ORD-2026-10001"}' \
  '{"template":"shipment_dispatched","to":"marcus.silva@shopflow.local","order":"ORD-2026-10002"}' \
  '{"template":"invoice_ready","to":"noah.brooks@shopflow.local","order":"ORD-2026-10006"}' >/dev/null
rc -n 0 LPUSH recent:viewed:cust_1001 SF-MT-4K-06 SF-DK-TB4-03 SF-KB-PRO-01 >/dev/null

rc -n 0 SADD tags:product:SF-KB-PRO-01 keyboard mechanical wireless hot-swap >/dev/null
rc -n 0 SADD online:users usr_1001 usr_1002 usr_1004 usr_1006 >/dev/null

rc -n 0 ZADD leaderboard:top_products 129 SF-KB-PRO-01 98 SF-MS-ERG-05 84 SF-HD-ANC-02 63 SF-SSD-2T-04 47 SF-MT-4K-06 >/dev/null
rc -n 0 ZADD metrics:api_latency_ms 18.4 "/api/v1/products" 42.7 "/api/v1/orders" 11.2 "/api/v1/health" 64.9 "/api/v1/search" >/dev/null

echo "[redis] Seeding DB 1 (sessions & rate limiters with TTL)..."
rc -n 1 HSET session:usr_1001 user_id "11111111-1111-4111-8111-111111111101" email "alice.chen@shopflow.local" role "enterprise" ip "10.24.0.14" >/dev/null
rc -n 1 EXPIRE session:usr_1001 7200 >/dev/null
rc -n 1 HSET session:usr_1002 user_id "11111111-1111-4111-8111-111111111102" email "marcus.silva@shopflow.local" role "gold" ip "10.24.0.88" >/dev/null
rc -n 1 EXPIRE session:usr_1002 3600 >/dev/null
rc -n 1 SET ratelimit:ip:192.168.1.10 17 EX 600 >/dev/null

echo "[redis] Seeding DB 2 (Redis Streams for event pipeline)..."
stream_len="$(rc -n 2 XLEN stream:order_events)"
if [ "$stream_len" = "0" ]; then
  rc -n 2 XADD stream:order_events '*' event order.created order_number ORD-2026-10001 total_cents 85104 currency USD >/dev/null
  rc -n 2 XADD stream:order_events '*' event payment.captured order_number ORD-2026-10001 provider stripe >/dev/null
  rc -n 2 XADD stream:order_events '*' event order.shipped order_number ORD-2026-10002 carrier dhl >/dev/null
  rc -n 2 XADD stream:order_events '*' event order.created order_number ORD-2026-10005 total_cents 31104 currency USD >/dev/null
fi

echo "[redis] Done."
