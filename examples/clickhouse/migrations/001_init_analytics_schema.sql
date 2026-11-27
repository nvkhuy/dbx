-- Migration 001: Initialize analytics database, migration tracking, and core OLAP tables

CREATE DATABASE IF NOT EXISTS analytics;

CREATE TABLE IF NOT EXISTS analytics.schema_migrations
(
    version    String,
    checksum   String,
    applied_at DateTime64(3, 'UTC') DEFAULT now64(3)
)
ENGINE = ReplacingMergeTree(applied_at)
ORDER BY version;

CREATE TABLE IF NOT EXISTS analytics.page_events
(
    event_id      UUID DEFAULT generateUUIDv4(),
    event_time    DateTime64(3, 'UTC'),
    session_id    String,
    customer_id   Nullable(UUID),
    event_type    LowCardinality(String),
    page_path     String,
    country_code  LowCardinality(FixedString(2)),
    device_type   LowCardinality(String),
    latency_ms    UInt32,
    properties    String DEFAULT '{}'
)
ENGINE = MergeTree
PARTITION BY toYYYYMM(event_time)
ORDER BY (event_type, country_code, event_time, session_id)
TTL toDateTime(event_time) + INTERVAL 365 DAY DELETE
SETTINGS index_granularity = 8192;

CREATE TABLE IF NOT EXISTS analytics.order_metrics
(
    order_id       UUID,
    order_number   String,
    order_date     Date,
    placed_at      DateTime64(3, 'UTC'),
    customer_tier  LowCardinality(String),
    country_code   LowCardinality(FixedString(2)),
    category_slug  LowCardinality(String),
    currency       LowCardinality(FixedString(3)),
    items_count    UInt16,
    gross_cents    UInt64,
    tax_cents      UInt64,
    status         LowCardinality(String),
    updated_at     DateTime64(3, 'UTC') DEFAULT now64(3)
)
ENGINE = ReplacingMergeTree(updated_at)
PARTITION BY toYYYYMM(order_date)
ORDER BY (country_code, category_slug, order_date, order_id)
SETTINGS index_granularity = 8192;
