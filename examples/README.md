# DBX Example Datastores Stack

A production-standard local Docker Compose environment for testing **DBX** against **7 datastores** using a unified e-commerce domain (**ShopFlow**):

- **PostgreSQL 16** — Multi-schema OLTP (`core`, `billing`, `audit`), custom enums, range partitions, triggers, views, materialized view, GIN/trigram indexes, RBAC roles, and checksum-tracked SQL migrations.
- **ClickHouse 24.8** — OLAP `MergeTree` / `ReplacingMergeTree` / `SummingMergeTree` tables, TTL policies, materialized view rollups, funnel view, SQL RBAC, and versioned migrations.
- **Redis 7.4** — AOF + RDB hybrid persistence, memory eviction policy, ACL users (`dbx_admin`, `dbx_readonly`), and rich key types (Strings, JSON, Hashes, Lists, Sets, Sorted Sets, Streams, TTLs) across DB `0`, `1`, and `2`.
- **MongoDB 7.0** — Authentication enabled, WiredTiger memory cap, `$jsonSchema` collection validators, unique/compound/full-text/TTL indexes, scoped DB users, and versioned JS migrations.
- **Elasticsearch 8.15** — Security & RBAC enabled, index templates, versioned indices (`products_v1`, `orders_v1`, `app_logs_2026_11`) behind stable aliases (`products`, `orders`, `app_logs`), nested mappings, and bulk seed data.
- **Apache Kafka 3.8** — Modern KRaft mode (no ZooKeeper), `SASL_PLAINTEXT` (`PLAIN`) authentication, auto-topic-creation disabled, delete & compacted topics, DLQ topic, seeded messages, and committed consumer groups with partial lag.
- **RabbitMQ 3.13** — AMQP + Management HTTP API, dedicated `shopflow` vhost, RBAC users, topic/direct/fanout/DLX exchanges, quorum & classic queues, DLX + TTL policy, bindings, and seeded messages.

---

## Prerequisites

- **Docker Engine** and **Docker Compose v2** (`docker compose version`)
- **GNU Make** (`make --version`)
- ~4–5 GB of available Docker RAM if running all 7 services simultaneously (or run individual services with `make up-<service>` / `make up-core`).
- All images are pinned multi-arch builds (`linux/amd64` and `linux/arm64`), running natively on both Intel/AMD and Apple Silicon.

---

## Quick Start

All commands below are run from the `examples/` directory:

```bash
cd examples

# 1. Create your local .env from the template (optional — defaults work out of the box)
make env

# 2. Start all 7 datastores, wait for healthchecks, apply migrations, and load seed data
make up

# 3. Verify health, authentication, schemas, and seeded records across every datastore
make verify
```

Need only a lightweight subset? Start individual datastores instead:

```bash
make up-core           # PostgreSQL + Redis + MongoDB
make up-postgres       # PostgreSQL only
make up-clickhouse     # ClickHouse only
make up-kafka          # Kafka only
make up-rabbitmq       # RabbitMQ only
```

---

## Production Standards Included

| Practice | Implementation |
| --- | --- |
| **Pinned multi-arch images** | No `:latest` tags; explicit versions supporting `amd64` and `arm64`. |
| **Loopback-only binding** | All ports bind to `127.0.0.1` by default (`BIND_ADDRESS` in `.env`). |
| **Authentication & RBAC** | Every datastore enforces authentication and provisions admin + least-privilege (`dbx_app` / `dbx_readonly`) accounts. |
| **Versioned migrations** | PostgreSQL, ClickHouse, MongoDB, and Elasticsearch track applied versions (with SHA-256 checksums for PG/CH/Mongo) in `schema_migrations`. |
| **Idempotent seeding** | Re-running `make seed` or `make up` never duplicates seed records or breaks topology. |
| **Healthchecks & limits** | Every container defines authenticated healthchecks, `mem_limit`, `restart: unless-stopped`, and JSON log rotation (`10m x 3`). |
| **Persistent volumes** | Named Docker volumes survive `make down`; wiping data requires `make reset CONFIRM=1`. |

---

## Frequent Makefile Commands

| Command | Description |
| --- | --- |
| `make help` | Show all available targets. |
| `make env` | Copy `.env.example` to `.env` if not already present. |
| `make config` | Validate `docker-compose.yml` syntax and variable interpolation. |
| `make up` | Start all 7 services (`--wait`), run migrations, seed data, and print credentials. |
| `make up-core` | Start and seed PostgreSQL, Redis, and MongoDB. |
| `make up-<service>` | Start and seed a single service (`postgres`, `clickhouse`, `redis`, `mongodb`, `elasticsearch`, `kafka`, `rabbitmq`). |
| `make ps` | Inspect container state, health status, and host ports. |
| `make logs` | Tail logs for all services (`make logs SERVICE=postgres` or `make logs-postgres` for one). |
| `make migrate` | Apply versioned schema migrations (PostgreSQL, ClickHouse, MongoDB, Elasticsearch). |
| `make seed` | Re-run idempotent migrations, seeds, and broker topology setup. |
| `make verify` | Run end-to-end verification (`make verify TARGET=postgres` for a single datastore). |
| `make credentials` | Print a quick-reference table of endpoints and credentials. |
| `make down` | Stop and remove containers while keeping data volumes intact. |
| `make reset CONFIRM=1` | Stop containers and **delete all persistent volumes** for a clean slate. |
| `make psql` / `make ch-cli` / `make redis-cli` / `make mongosh` | Open an interactive CLI shell inside the corresponding container. |
| `make kafka-topics` | Inspect Kafka topics, partitions, configs, and consumer group lag. |
| `make rmq-status` | Inspect RabbitMQ vhosts, queues, and message counts. |

---

## Testing Each Datastore Connection in DBX

Default credentials below come from [`.env.example`](.env.example). If you customized `.env`, run `make credentials` to view your active settings.

### 1. PostgreSQL

**DBX Connection Form**

| Field | Value |
| --- | --- |
| **Type** | `PostgreSQL` |
| **Host** | `127.0.0.1` |
| **Port** | `5432` |
| **Database** | `shopflow` |
| **Username** | `dbx_admin` (or `dbx_app` / `dbx_readonly`) |
| **Password** | `DbxPgAdmin_2026` (or `DbxPgApp_2026` / `DbxPgRead_2026`) |
| **SSL** | Disabled (local loopback) |

Connection URL:
```text
postgresql://dbx_admin:DbxPgAdmin_2026@127.0.0.1:5432/shopflow
```

**What to Test in DBX**
1. Click **Test Connection** and verify `shopflow` connects cleanly.
2. Expand the **Schema Browser** and inspect schemas `core`, `billing`, `audit`, and `public` (`schema_migrations`).
3. Open **ER Diagram** on `core` + `billing` to inspect foreign key relationships (`customers` → `orders` → `order_items` → `products` → `categories`, plus `payments` & `invoices`).
4. Inspect **Views** (`core.v_order_summary`, `billing.v_daily_revenue`), **Materialized Views** (`billing.mv_customer_ltv`), **Triggers** (`trg_orders_audit`), and **Partitions** (`audit.event_log_2026_11`).
5. Run test queries in the **Query Editor** (and test **Explain Plan**):

```sql
-- Multi-schema order summary view
SELECT * FROM core.v_order_summary ORDER BY placed_at DESC;

-- Verify trigger-driven partitioned audit trail
SELECT entity_type, action, actor, payload, created_at
FROM audit.event_log
ORDER BY created_at DESC
LIMIT 10;

-- Verify applied schema migrations and checksums
SELECT version, left(checksum, 12) AS checksum_prefix, applied_at
FROM public.schema_migrations
ORDER BY version;
```

6. Optional RBAC test: connect as `dbx_readonly` / `DbxPgRead_2026` and confirm `SELECT` succeeds while `DELETE FROM core.orders` is denied by PostgreSQL.

---

### 2. ClickHouse

**DBX Connection Form**

| Field | Value |
| --- | --- |
| **Type** | `ClickHouse` |
| **Host** | `127.0.0.1` |
| **Port** | `8123` *(HTTP interface used by DBX; Native TCP is also exposed on `9000`)* |
| **Database** | `analytics` |
| **Username** | `dbx_admin` (or `dbx_readonly`) |
| **Password** | `DbxChAdmin_2026` (or `DbxChRead_2026`) |

**What to Test in DBX**
1. Click **Test Connection** and expand the `analytics` database.
2. Inspect `page_events` (`MergeTree` with TTL), `order_metrics` (`ReplacingMergeTree`), `daily_revenue_agg` (`SummingMergeTree`), `mv_daily_revenue` (Materialized View), and `v_conversion_funnel` (View).
3. Run analytical queries in the **Query Editor**:

```sql
-- Conversion funnel view by day and country
SELECT * FROM analytics.v_conversion_funnel;

-- Pre-aggregated daily revenue populated by Materialized View
SELECT
    order_date,
    country_code,
    category_slug,
    sum(orders_count) AS orders,
    sum(units_sold) AS units,
    round(sum(gross_cents) / 100.0, 2) AS gross_usd
FROM analytics.daily_revenue_agg
GROUP BY order_date, country_code, category_slug
ORDER BY order_date DESC, gross_usd DESC;

-- Check applied migrations
SELECT * FROM analytics.schema_migrations FINAL ORDER BY version;
```

---

### 3. Redis

**DBX Connection Form**

| Field | Value |
| --- | --- |
| **Type** | `Redis` |
| **Host** | `127.0.0.1` |
| **Port** | `6379` |
| **Username** | `dbx_admin` *(or leave empty to use `default` user, or `dbx_readonly`)* |
| **Password** | `DbxRedisAdmin_2026` *(or `DbxRedisRead_2026` for read-only ACL)* |
| **Database** | `0` *(seed data exists in DB `0`, `1`, and `2`)* |

Connection URL:
```text
redis://dbx_admin:DbxRedisAdmin_2026@127.0.0.1:6379/0
```

**What to Test in DBX**
1. Click **Test Connection** and open the **Redis Browser**.
2. Browse **DB 0** and inspect every Redis data type:
   - **String (JSON)**: `app:config:feature_flags`, `cache:product:SF-KB-PRO-01` (check TTL!)
   - **Hash**: `cart:cust_1001`, `product:stats:SF-KB-PRO-01`
   - **List**: `queue:email:pending`, `recent:viewed:cust_1001`
   - **Set**: `tags:product:SF-KB-PRO-01`, `online:users`
   - **Sorted Set (ZSet)**: `leaderboard:top_products`, `metrics:api_latency_ms`
3. Switch to **DB 1** to inspect expiring sessions (`session:usr_1001`) and rate-limit keys (`ratelimit:ip:192.168.1.10`).
4. Switch to **DB 2** to inspect the Redis Stream `stream:order_events`.
5. Run commands in the **Redis Console**:
   ```text
   PING
   ACL LIST
   ZREVRANGE leaderboard:top_products 0 -1 WITHSCORES
   ```

---

### 4. MongoDB

**DBX Connection Form**

| Field | Value |
| --- | --- |
| **Type** | `MongoDB` |
| **Host** | `127.0.0.1` |
| **Port** | `27017` |
| **Database** | `shopflow` |
| **Username** | `dbx_admin` *(Admin)* — or `dbx_app` / `dbx_readonly` *(scoped to `shopflow`)* |
| **Password** | `DbxMongoAdmin_2026` *(or `DbxMongoApp_2026` / `DbxMongoRead_2026`)* |
| **URL Params / Auth DB** | `authSource=admin` for `dbx_admin` *(or `authSource=shopflow` for `dbx_app` / `dbx_readonly`)* |

Connection URLs:
```text
# Root admin
mongodb://dbx_admin:DbxMongoAdmin_2026@127.0.0.1:27017/shopflow?authSource=admin

# Scoped application user
mongodb://dbx_app:DbxMongoApp_2026@127.0.0.1:27017/shopflow?authSource=shopflow
```

**What to Test in DBX**
1. Click **Test Connection** and open the `shopflow` database in the **MongoDB Browser**.
2. Inspect collections: `catalog_products`, `customer_profiles`, `order_snapshots`, `session_logs`, and `schema_migrations`.
3. Inspect indexes (unique `uq_catalog_sku`, full-text `idx_catalog_fulltext`, TTL `ttl_session_expires_at`).
4. Run filter & aggregation queries:

```javascript
// Filter nested document fields
db.catalog_products.find({ category: "workstation", priceCents: { $gte: 20000 } })

// Aggregation pipeline: order revenue by status
db.order_snapshots.aggregate([
  { $group: { _id: "$status", orders: { $sum: 1 }, totalCents: { $sum: "$totalCents" } } },
  { $sort: { totalCents: -1 } }
])
```

5. Test JSON Schema validation by attempting to insert an invalid product document missing `sku` — MongoDB will reject it cleanly.

---

### 5. Elasticsearch

**DBX Connection Form**

| Field | Value |
| --- | --- |
| **Type** | `Elasticsearch` |
| **Protocol / SSL** | `HTTP` (SSL disabled for local testing; HTTP Basic Auth enabled) |
| **Host** | `127.0.0.1` |
| **Port** | `9200` |
| **Username** | `elastic` (or `dbx_readonly`) |
| **Password** | `DbxEsAdmin_2026` (or `DbxEsRead_2026`) |

**What to Test in DBX**
1. Click **Test Connection** and inspect cluster health and indices (`products_v1`, `orders_v1`, `app_logs_2026_11`, `schema_migrations`) and aliases (`products`, `orders`, `app_logs`).
2. Run Search / DSL queries in DBX (or verify via `curl`):

```json
POST /products/_search
{
  "query": {
    "bool": {
      "must": [{ "match": { "description": "wireless" } }],
      "filter": [{ "term": { "in_stock": true } }]
    }
  },
  "sort": [{ "rating": "desc" }]
}
```

```json
POST /app_logs/_search
{
  "query": { "terms": { "log.level": ["WARN", "ERROR"] } },
  "sort": [{ "@timestamp": "desc" }]
}
```

Quick CLI verification:
```bash
curl -u elastic:DbxEsAdmin_2026 "http://127.0.0.1:9200/_cat/indices?v"
```

---

### 6. Apache Kafka

**DBX Connection Form**

| Field | Value |
| --- | --- |
| **Type** | `Message Queue` → `Apache Kafka` |
| **Bootstrap Servers** | `127.0.0.1:9092` |
| **Security Protocol** | `SASL_PLAINTEXT` |
| **SASL Mechanism** | `PLAIN` |
| **Username** | `dbx_admin` (or `dbx_app` / `dbx_readonly`) |
| **Password** | `DbxKafkaAdmin_2026` (or `DbxKafkaApp_2026` / `DbxKafkaRead_2026`) |

> **Note:** Kafka's SASL `PLAIN` credentials are loaded from [`kafka/config/kafka_server_jaas.conf`](kafka/config/kafka_server_jaas.conf) (and [`kafka/config/client.properties`](kafka/config/client.properties) for CLI tools). If you change Kafka passwords in `.env`, update those two config files accordingly and restart Kafka.

**What to Test in DBX**
1. Click **Test Connection** and verify the broker cluster info loads.
2. Open the **Topics** tab and inspect:
   - `orders.events` (3 partitions, seeded JSON order events with keys)
   - `orders.dlq` (1 partition, dead-letter error payload)
   - `payments.transactions` (3 partitions)
   - `inventory.updates` (3 partitions, `cleanup.policy=compact`)
   - `notifications.outbound` (2 partitions)
3. **Peek Messages** on `orders.events` and verify keys (`ORD-2026-10001`, etc.) and JSON payloads.
4. Open **Consumer Groups** and inspect `order-processor-group` (intentionally has partial lag on `orders.events`) and `analytics-sink-group`.
5. Test **Produce Message** from DBX into `orders.events` and verify it appears when peeking.

---

### 7. RabbitMQ

**DBX Connection Form**

| Field | Value |
| --- | --- |
| **Type** | `Message Queue` → `RabbitMQ` |
| **Host / AMQP Address** | `127.0.0.1` |
| **AMQP Port** | `5672` |
| **Management URL** | `http://127.0.0.1:15672` |
| **Virtual Host** | `shopflow` *(default `/` is also accessible by `dbx_admin`)* |
| **Username** | `dbx_admin` (or `dbx_app` / `dbx_readonly`) |
| **Password** | `DbxMqAdmin_2026` (or `DbxMqApp_2026` / `DbxMqRead_2026`) |

Connection URL (AMQP):
```text
amqp://dbx_admin:DbxMqAdmin_2026@127.0.0.1:5672/shopflow
```

**What to Test in DBX**
1. Click **Test Connection** and select the `shopflow` virtual host.
2. Inspect **Exchanges**: `shopflow.orders` (topic), `shopflow.payments` (direct), `shopflow.notifications` (fanout), and `shopflow.dlx` (direct).
3. Inspect **Queues** (both quorum and classic):
   - `orders.created`
   - `orders.fulfillment`
   - `orders.dlq`
   - `payments.process`
   - `notifications.email`
   - `notifications.sms`
4. **Peek Messages** on `orders.created`, `payments.process`, and `orders.dlq` to inspect JSON payloads and headers.
5. Inspect **Policies** (`shopflow-dlx-policy`) and **Users/Permissions** (`dbx_admin`, `dbx_app`, `dbx_readonly`).
6. Optionally open the RabbitMQ Management UI in a browser at `http://127.0.0.1:15672` using `dbx_admin` / `DbxMqAdmin_2026`.

---

## Adding New Schema Migrations

Each migration-enabled datastore tracks versions in its `schema_migrations` table/collection/index:

- **PostgreSQL**: add `postgres/migrations/004_<name>.sql` and run `make migrate-postgres`.
- **ClickHouse**: add `clickhouse/migrations/003_<name>.sql` and run `make migrate-clickhouse`.
- **MongoDB**: add `mongodb/migrations/003_<name>.js` and run `make migrate-mongodb`.
- **Elasticsearch**: add a mapping file under `elasticsearch/migrations/` and register it in `elasticsearch/migrate.sh`, then run `make migrate-elasticsearch`.

> Modifying an already-applied migration file in PostgreSQL, ClickHouse, or MongoDB will intentionally fail with a **SHA-256 checksum mismatch** — matching production migration safety standards. To test edits from scratch, run `make reset CONFIRM=1 && make up`.

---

## Directory Layout

```text
examples/
├── .env.example                 # Template environment variables & credentials
├── docker-compose.yml           # All 7 production-configured services
├── Makefile                     # Frequent lifecycle, migration, shell & verify targets
├── README.md                    # This guide
├── postgres/                    # postgresql.conf, migrations/, seeds/, migrate.sh
├── clickhouse/                  # config.d/custom.xml, migrations/, seeds/, migrate.sh
├── redis/                       # redis.conf, seed.sh (ACLs + multi-DB data types)
├── mongodb/                     # mongod.conf, init/, migrations/, seeds/, migrate.sh
├── elasticsearch/               # migrations/ (templates & mappings), seeds/ (NDJSON), migrate.sh
├── kafka/                       # JAAS + client SASL configs, init.sh (topics, msgs, groups)
├── rabbitmq/                    # rabbitmq.conf, init.sh (vhosts, RBAC, queues, policies, msgs)
└── scripts/
    └── verify.sh                # Automated end-to-end verification across all 7 datastores
```

---

## Troubleshooting

- **Port already in use**: Override the conflicting port in `examples/.env` (for example `POSTGRES_PORT=5433`) and run `make up`.
- **Elasticsearch fails to start with low memory**: Ensure Docker Desktop has at least 4–6 GB allocated, or adjust `ES_JAVA_OPTS` in `.env`.
- **Clean slate after testing destructive edits in DBX**:
  ```bash
  make reset CONFIRM=1
  make up
  make verify
  ```
