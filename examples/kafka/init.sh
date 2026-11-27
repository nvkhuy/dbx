#!/bin/sh
# Idempotent Apache Kafka topic creation, config tuning, seed messages, and consumer group setup.
set -eu

BOOTSTRAP="${KAFKA_BOOTSTRAP:-kafka:29092}"
CLIENT_CFG="${KAFKA_CLIENT_CONFIG:-/etc/kafka/client.properties}"
KAFKA_BIN="/opt/kafka/bin"

create_topic() {
  topic="$1"
  partitions="$2"
  extra_configs="$3"

  if "$KAFKA_BIN/kafka-topics.sh" --bootstrap-server "$BOOTSTRAP" --command-config "$CLIENT_CFG" --list | grep -qx "$topic"; then
    echo "[kafka] Topic $topic already exists; skipping."
    return 0
  fi

  echo "[kafka] Creating topic $topic (partitions=$partitions)..."
  # shellcheck disable=SC2086
  "$KAFKA_BIN/kafka-topics.sh" \
    --bootstrap-server "$BOOTSTRAP" \
    --command-config "$CLIENT_CFG" \
    --create \
    --if-not-exists \
    --topic "$topic" \
    --partitions "$partitions" \
    --replication-factor 1 \
    $extra_configs
}

create_topic "orders.events"           3 "--config retention.ms=604800000 --config cleanup.policy=delete"
create_topic "orders.dlq"              1 "--config retention.ms=2592000000 --config cleanup.policy=delete"
create_topic "payments.transactions"   3 "--config retention.ms=604800000 --config cleanup.policy=delete"
create_topic "inventory.updates"       3 "--config cleanup.policy=compact --config min.cleanable.dirty.ratio=0.1"
create_topic "notifications.outbound"  2 "--config retention.ms=259200000 --config cleanup.policy=delete"

topic_has_messages() {
  topic="$1"
  total="$("$KAFKA_BIN/kafka-get-offsets.sh" --bootstrap-server "$BOOTSTRAP" --command-config "$CLIENT_CFG" --topic "$topic" --time -1 2>/dev/null | awk -F: '{sum+=$3} END {print sum+0}')"
  [ "$total" -gt 0 ]
}

if ! topic_has_messages "orders.events"; then
  echo "[kafka] Producing seed events to orders.events..."
  "$KAFKA_BIN/kafka-console-producer.sh" \
    --bootstrap-server "$BOOTSTRAP" \
    --producer.config "$CLIENT_CFG" \
    --topic orders.events \
    --property "parse.key=true" \
    --property "key.separator=|" <<'EOF'
ORD-2026-10001|{"event":"order.created","order_number":"ORD-2026-10001","customer_email":"alice.chen@shopflow.local","total_cents":85104,"currency":"USD","occurred_at":"2026-11-18T14:22:00Z"}
ORD-2026-10002|{"event":"order.shipped","order_number":"ORD-2026-10002","carrier":"DHL","tracking":"DHL77889900","occurred_at":"2026-11-22T11:00:00Z"}
ORD-2026-10003|{"event":"order.processing","order_number":"ORD-2026-10003","warehouse":"SG-EAST-1","occurred_at":"2026-11-24T12:05:00Z"}
ORD-2026-10004|{"event":"order.confirmed","order_number":"ORD-2026-10004","customer_email":"kenji.sato@shopflow.local","total_cents":64692,"occurred_at":"2026-11-26T03:06:00Z"}
ORD-2026-10005|{"event":"order.created","order_number":"ORD-2026-10005","customer_email":"elena.rodriguez@shopflow.local","total_cents":31104,"occurred_at":"2026-11-27T08:50:00Z"}
EOF
fi

if ! topic_has_messages "orders.dlq"; then
  echo "[kafka] Producing sample dead-letter message to orders.dlq..."
  "$KAFKA_BIN/kafka-console-producer.sh" \
    --bootstrap-server "$BOOTSTRAP" \
    --producer.config "$CLIENT_CFG" \
    --topic orders.dlq \
    --property "parse.key=true" \
    --property "key.separator=|" <<'EOF'
ORD-2026-10005|{"original_topic":"orders.events","error":"shipping-gateway timeout 503","retries":3,"failed_at":"2026-11-27T08:52:40Z"}
EOF
fi

if ! topic_has_messages "payments.transactions"; then
  echo "[kafka] Producing seed events to payments.transactions..."
  "$KAFKA_BIN/kafka-console-producer.sh" \
    --bootstrap-server "$BOOTSTRAP" \
    --producer.config "$CLIENT_CFG" \
    --topic payments.transactions \
    --property "parse.key=true" \
    --property "key.separator=|" <<'EOF'
pi_3QShopFlow0001|{"payment_ref":"pi_3QShopFlow0001","order_number":"ORD-2026-10001","provider":"stripe","status":"captured","amount_cents":85104}
pi_3QShopFlow0002|{"payment_ref":"pi_3QShopFlow0002","order_number":"ORD-2026-10002","provider":"stripe","status":"captured","amount_cents":46224}
ady_99ShopFlow0003|{"payment_ref":"ady_99ShopFlow0003","order_number":"ORD-2026-10003","provider":"adyen","status":"captured","amount_cents":38664}
EOF
fi

if ! topic_has_messages "inventory.updates"; then
  echo "[kafka] Producing compacted snapshots to inventory.updates..."
  "$KAFKA_BIN/kafka-console-producer.sh" \
    --bootstrap-server "$BOOTSTRAP" \
    --producer.config "$CLIENT_CFG" \
    --topic inventory.updates \
    --property "parse.key=true" \
    --property "key.separator=|" <<'EOF'
SF-KB-PRO-01|{"sku":"SF-KB-PRO-01","stock_qty":42,"warehouse":"US-WEST-2","updated_at":"2026-11-27T08:50:00Z"}
SF-HD-ANC-02|{"sku":"SF-HD-ANC-02","stock_qty":28,"warehouse":"EU-WEST-1","updated_at":"2026-11-27T08:50:00Z"}
SF-MT-4K-06|{"sku":"SF-MT-4K-06","stock_qty":14,"warehouse":"US-WEST-2","updated_at":"2026-11-27T08:51:15Z"}
EOF
fi

if ! topic_has_messages "notifications.outbound"; then
  echo "[kafka] Producing seed events to notifications.outbound..."
  "$KAFKA_BIN/kafka-console-producer.sh" \
    --bootstrap-server "$BOOTSTRAP" \
    --producer.config "$CLIENT_CFG" \
    --topic notifications.outbound \
    --property "parse.key=true" \
    --property "key.separator=|" <<'EOF'
notif-10001|{"channel":"email","to":"alice.chen@shopflow.local","template":"order_delivered","order_number":"ORD-2026-10001"}
notif-10002|{"channel":"email","to":"marcus.silva@shopflow.local","template":"order_shipped","order_number":"ORD-2026-10002"}
EOF
fi

echo "[kafka] Seeding consumer groups with committed offsets (and intentional partial lag for inspection)..."
"$KAFKA_BIN/kafka-console-consumer.sh" \
  --bootstrap-server "$BOOTSTRAP" \
  --consumer.config "$CLIENT_CFG" \
  --topic orders.events \
  --group order-processor-group \
  --from-beginning \
  --max-messages 3 \
  --timeout-ms 8000 >/dev/null 2>&1 || true

"$KAFKA_BIN/kafka-console-consumer.sh" \
  --bootstrap-server "$BOOTSTRAP" \
  --consumer.config "$CLIENT_CFG" \
  --topic payments.transactions \
  --group analytics-sink-group \
  --from-beginning \
  --max-messages 3 \
  --timeout-ms 8000 >/dev/null 2>&1 || true

echo "[kafka] Done."
