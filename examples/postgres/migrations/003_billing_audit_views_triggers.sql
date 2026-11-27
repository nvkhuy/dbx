-- Migration 003: Billing tables, range-partitioned audit log, views, functions, and triggers

CREATE TABLE IF NOT EXISTS billing.payments (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id        UUID NOT NULL REFERENCES core.orders(id) ON DELETE RESTRICT,
    provider        TEXT NOT NULL,
    provider_ref    TEXT NOT NULL UNIQUE,
    status          billing.payment_status NOT NULL DEFAULT 'authorized',
    amount_cents    INTEGER NOT NULL CHECK (amount_cents > 0),
    currency        CHAR(3) NOT NULL DEFAULT 'USD',
    captured_at     TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS billing.invoices (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    invoice_number  TEXT NOT NULL UNIQUE,
    order_id        UUID NOT NULL UNIQUE REFERENCES core.orders(id) ON DELETE RESTRICT,
    payment_id      UUID REFERENCES billing.payments(id) ON DELETE SET NULL,
    issued_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    due_at          TIMESTAMPTZ NOT NULL,
    paid_at         TIMESTAMPTZ,
    total_cents     INTEGER NOT NULL CHECK (total_cents >= 0),
    currency        CHAR(3) NOT NULL DEFAULT 'USD'
);

CREATE INDEX IF NOT EXISTS idx_payments_order_status ON billing.payments (order_id, status);
CREATE INDEX IF NOT EXISTS idx_invoices_due_unpaid ON billing.invoices (due_at) WHERE paid_at IS NULL;

-- Range-partitioned audit table (monthly partitions)
CREATE TABLE IF NOT EXISTS audit.event_log (
    id              BIGINT GENERATED ALWAYS AS IDENTITY,
    entity_type     TEXT NOT NULL,
    entity_id       TEXT NOT NULL,
    action          TEXT NOT NULL,
    actor           TEXT NOT NULL DEFAULT 'system',
    payload         JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (id, created_at)
) PARTITION BY RANGE (created_at);

CREATE TABLE IF NOT EXISTS audit.event_log_2026_10 PARTITION OF audit.event_log
    FOR VALUES FROM ('2026-10-01 00:00:00+00') TO ('2026-11-01 00:00:00+00');

CREATE TABLE IF NOT EXISTS audit.event_log_2026_11 PARTITION OF audit.event_log
    FOR VALUES FROM ('2026-11-01 00:00:00+00') TO ('2026-12-01 00:00:00+00');

CREATE TABLE IF NOT EXISTS audit.event_log_2026_12 PARTITION OF audit.event_log
    FOR VALUES FROM ('2026-12-01 00:00:00+00') TO ('2027-01-01 00:00:00+00');

CREATE TABLE IF NOT EXISTS audit.event_log_default PARTITION OF audit.event_log DEFAULT;

CREATE INDEX IF NOT EXISTS idx_event_log_entity ON audit.event_log (entity_type, entity_id, created_at DESC);

-- Functions & triggers
CREATE OR REPLACE FUNCTION core.fn_touch_updated_at()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = NOW();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trg_customers_touch_updated_at ON core.customers;
CREATE TRIGGER trg_customers_touch_updated_at
    BEFORE UPDATE ON core.customers
    FOR EACH ROW EXECUTE FUNCTION core.fn_touch_updated_at();

DROP TRIGGER IF EXISTS trg_products_touch_updated_at ON core.products;
CREATE TRIGGER trg_products_touch_updated_at
    BEFORE UPDATE ON core.products
    FOR EACH ROW EXECUTE FUNCTION core.fn_touch_updated_at();

DROP TRIGGER IF EXISTS trg_orders_touch_updated_at ON core.orders;
CREATE TRIGGER trg_orders_touch_updated_at
    BEFORE UPDATE ON core.orders
    FOR EACH ROW EXECUTE FUNCTION core.fn_touch_updated_at();

CREATE OR REPLACE FUNCTION audit.fn_record_order_change()
RETURNS TRIGGER AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        INSERT INTO audit.event_log (entity_type, entity_id, action, actor, payload)
        VALUES ('order', NEW.id::text, 'order.created', current_user, jsonb_build_object('order_number', NEW.order_number, 'status', NEW.status, 'total_cents', NEW.total_cents));
    ELSIF TG_OP = 'UPDATE' AND OLD.status IS DISTINCT FROM NEW.status THEN
        INSERT INTO audit.event_log (entity_type, entity_id, action, actor, payload)
        VALUES ('order', NEW.id::text, 'order.status_changed', current_user, jsonb_build_object('order_number', NEW.order_number, 'from', OLD.status, 'to', NEW.status));
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trg_orders_audit ON core.orders;
CREATE TRIGGER trg_orders_audit
    AFTER INSERT OR UPDATE ON core.orders
    FOR EACH ROW EXECUTE FUNCTION audit.fn_record_order_change();

-- Analytical & operational views
CREATE OR REPLACE VIEW core.v_order_summary AS
SELECT
    o.id AS order_id,
    o.order_number,
    c.email AS customer_email,
    c.full_name AS customer_name,
    c.tier AS customer_tier,
    o.status,
    COUNT(oi.id) AS line_item_count,
    COALESCE(SUM(oi.quantity), 0) AS total_units,
    ROUND(o.total_cents / 100.0, 2) AS total_amount,
    o.currency,
    p.status AS payment_status,
    o.placed_at
FROM core.orders o
JOIN core.customers c ON c.id = o.customer_id
LEFT JOIN core.order_items oi ON oi.order_id = o.id
LEFT JOIN billing.payments p ON p.order_id = o.id
GROUP BY o.id, c.email, c.full_name, c.tier, p.status;

CREATE OR REPLACE VIEW billing.v_daily_revenue AS
SELECT
    DATE_TRUNC('day', o.placed_at) AS order_day,
    o.currency,
    COUNT(DISTINCT o.id) AS order_count,
    ROUND(SUM(o.total_cents) / 100.0, 2) AS gross_revenue
FROM core.orders o
WHERE o.status NOT IN ('cancelled', 'refunded')
GROUP BY DATE_TRUNC('day', o.placed_at), o.currency
ORDER BY order_day DESC;

CREATE MATERIALIZED VIEW IF NOT EXISTS billing.mv_customer_ltv AS
SELECT
    c.id AS customer_id,
    c.email,
    c.full_name,
    c.tier,
    COUNT(o.id) AS total_orders,
    COALESCE(SUM(o.total_cents), 0) AS lifetime_value_cents,
    MAX(o.placed_at) AS last_order_at
FROM core.customers c
LEFT JOIN core.orders o ON o.customer_id = c.id AND o.status NOT IN ('cancelled', 'refunded')
GROUP BY c.id, c.email, c.full_name, c.tier;

CREATE UNIQUE INDEX IF NOT EXISTS idx_mv_customer_ltv_customer_id ON billing.mv_customer_ltv (customer_id);
