-- Migration 002: SummingMergeTree rollups, Materialized View, and Funnel View

CREATE TABLE IF NOT EXISTS analytics.daily_revenue_agg
(
    order_date    Date,
    country_code  LowCardinality(FixedString(2)),
    category_slug LowCardinality(String),
    currency      LowCardinality(FixedString(3)),
    orders_count  UInt64,
    units_sold    UInt64,
    gross_cents   UInt64
)
ENGINE = SummingMergeTree
PARTITION BY toYYYYMM(order_date)
ORDER BY (order_date, country_code, category_slug, currency);

CREATE MATERIALIZED VIEW IF NOT EXISTS analytics.mv_daily_revenue
TO analytics.daily_revenue_agg
AS
SELECT
    order_date,
    country_code,
    category_slug,
    currency,
    toUInt64(1)           AS orders_count,
    toUInt64(items_count) AS units_sold,
    gross_cents
FROM analytics.order_metrics
WHERE status NOT IN ('cancelled', 'refunded');

CREATE OR REPLACE VIEW analytics.v_conversion_funnel AS
SELECT
    toDate(event_time) AS event_day,
    country_code,
    countIf(event_type = 'page_view')       AS page_views,
    countIf(event_type = 'add_to_cart')     AS add_to_carts,
    countIf(event_type = 'checkout_start')  AS checkout_starts,
    countIf(event_type = 'order_completed') AS orders_completed,
    round(
        if(
            countIf(event_type = 'page_view') = 0,
            0,
            countIf(event_type = 'order_completed') * 100.0 / countIf(event_type = 'page_view')
        ),
        2
    ) AS conversion_rate_pct
FROM analytics.page_events
GROUP BY event_day, country_code
ORDER BY event_day DESC, country_code ASC;
