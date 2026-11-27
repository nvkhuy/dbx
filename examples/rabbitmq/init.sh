#!/bin/sh
# Idempotent RabbitMQ topology, RBAC users, policies, exchanges, queues, bindings, and seed messages.
set -eu

python3 - <<'PY'
import base64
import json
import os
import urllib.error
import urllib.request

api_base = os.environ.get("RMQ_API", "http://127.0.0.1:15672/api").rstrip("/")
admin_user = os.environ.get("RABBITMQ_DEFAULT_USER", "dbx_admin")
admin_pass = os.environ.get("RABBITMQ_DEFAULT_PASS", "DbxMqAdmin_2026")
app_user = os.environ.get("RABBITMQ_APP_USER", "dbx_app")
app_pass = os.environ.get("RABBITMQ_APP_PASS", "DbxMqApp_2026")
ro_user = os.environ.get("RABBITMQ_READONLY_USER", "dbx_readonly")
ro_pass = os.environ.get("RABBITMQ_READONLY_PASSWORD", "DbxMqRead_2026")
vhost = os.environ.get("RABBITMQ_VHOST", "shopflow")

auth = base64.b64encode(f"{admin_user}:{admin_pass}".encode()).decode()
headers = {
    "Authorization": f"Basic {auth}",
    "Content-Type": "application/json",
}


def rmq_api(method: str, path: str, payload=None):
    data = json.dumps(payload).encode() if payload is not None else None
    req = urllib.request.Request(f"{api_base}{path}", data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=15) as resp:
            raw = resp.read().decode()
            return json.loads(raw) if raw else {}
    except urllib.error.HTTPError as err:
        body = err.read().decode(errors="replace")
        raise RuntimeError(f"RabbitMQ API {method} {path} failed ({err.code}): {body}") from err


print(f"[rabbitmq] Creating virtual host {vhost}...")
rmq_api("PUT", f"/vhosts/{vhost}", {"description": "ShopFlow production-style vhost", "tags": "production"})

print(f"[rabbitmq] Configuring least-privilege users ({app_user}, {ro_user})...")
rmq_api("PUT", f"/users/{app_user}", {"password": app_pass, "tags": "management"})
rmq_api("PUT", f"/users/{ro_user}", {"password": ro_pass, "tags": "monitoring"})

print("[rabbitmq] Granting vhost permissions...")
rmq_api("PUT", f"/permissions/{vhost}/{admin_user}", {"configure": ".*", "write": ".*", "read": ".*"})
rmq_api("PUT", f"/permissions/%2F/{admin_user}", {"configure": ".*", "write": ".*", "read": ".*"})
rmq_api(
    "PUT",
    f"/permissions/{vhost}/{app_user}",
    {"configure": "^(orders|payments|notifications)\\..*", "write": ".*", "read": ".*"},
)
rmq_api("PUT", f"/permissions/{vhost}/{ro_user}", {"configure": "^$", "write": "^$", "read": ".*"})

print("[rabbitmq] Applying dead-letter & TTL policy...")
rmq_api(
    "PUT",
    f"/policies/{vhost}/shopflow-dlx-policy",
    {
        "pattern": "^(orders|payments)\\.(?!dlq$).*",
        "apply-to": "queues",
        "priority": 10,
        "definition": {
            "dead-letter-exchange": "shopflow.dlx",
            "dead-letter-routing-key": "orders.dlq",
            "message-ttl": 604800000,
        },
    },
)

print("[rabbitmq] Declaring exchanges...")
exchanges = {
    "shopflow.orders": "topic",
    "shopflow.payments": "direct",
    "shopflow.notifications": "fanout",
    "shopflow.dlx": "direct",
}
for name, kind in exchanges.items():
    rmq_api("PUT", f"/exchanges/{vhost}/{name}", {"type": kind, "durable": True, "auto_delete": False})

print("[rabbitmq] Declaring durable queues...")
queues = {
    "orders.created": "quorum",
    "orders.fulfillment": "quorum",
    "orders.dlq": "classic",
    "payments.process": "quorum",
    "notifications.email": "classic",
    "notifications.sms": "classic",
}
for name, qtype in queues.items():
    rmq_api(
        "PUT",
        f"/queues/{vhost}/{name}",
        {"durable": True, "auto_delete": False, "arguments": {"x-queue-type": qtype}},
    )

print("[rabbitmq] Declaring exchange-to-queue bindings...")
bindings = [
    ("shopflow.orders", "orders.created", "order.created.#"),
    ("shopflow.orders", "orders.fulfillment", "order.confirmed.#"),
    ("shopflow.dlx", "orders.dlq", "orders.dlq"),
    ("shopflow.payments", "payments.process", "payment.authorize"),
    ("shopflow.notifications", "notifications.email", ""),
    ("shopflow.notifications", "notifications.sms", ""),
]
for exchange, queue, rkey in bindings:
    body = {"routing_key": rkey} if rkey else {}
    rmq_api("POST", f"/bindings/{vhost}/e/{exchange}/q/{queue}", body)

queue_info = rmq_api("GET", f"/queues/{vhost}/orders.created")
msg_count = int(queue_info.get("messages", 0))
if msg_count == 0:
    print("[rabbitmq] Publishing seed messages...")
    messages = [
        (
            "shopflow.orders",
            "order.created.de",
            "msg-ord-10005",
            {"order_number": "ORD-2026-10005", "customer": "elena.rodriguez@shopflow.local", "total_cents": 31104},
        ),
        (
            "shopflow.orders",
            "order.confirmed.jp",
            "msg-ord-10004",
            {"order_number": "ORD-2026-10004", "customer": "kenji.sato@shopflow.local", "warehouse": "JP-TYO-1"},
        ),
        (
            "shopflow.payments",
            "payment.authorize",
            "msg-pay-10004",
            {"order_number": "ORD-2026-10004", "provider": "stripe", "amount_cents": 64692},
        ),
        (
            "shopflow.notifications",
            "",
            "msg-ntf-10002",
            {"event": "order.shipped", "order_number": "ORD-2026-10002", "recipient": "marcus.silva@shopflow.local"},
        ),
        (
            "shopflow.dlx",
            "orders.dlq",
            "msg-dlq-10005",
            {"order_number": "ORD-2026-10005", "reason": "carrier_api_503", "attempts": 3},
        ),
    ]
    for exchange, rkey, msg_id, payload in messages:
        rmq_api(
            "POST",
            f"/exchanges/{vhost}/{exchange}/publish",
            {
                "properties": {"content_type": "application/json", "delivery_mode": 2, "message_id": msg_id},
                "routing_key": rkey,
                "payload": json.dumps(payload),
                "payload_encoding": "string",
            },
        )
else:
    print(f"[rabbitmq] Seed messages already present in orders.created ({msg_count}); skipping.")

print("[rabbitmq] Done.")
PY
