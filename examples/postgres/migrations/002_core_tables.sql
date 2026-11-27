-- Migration 002: Core relational tables, constraints, foreign keys, and indexes

CREATE TABLE IF NOT EXISTS core.customers (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email           TEXT NOT NULL UNIQUE,
    full_name       TEXT NOT NULL,
    tier            core.customer_tier NOT NULL DEFAULT 'standard',
    country_code    CHAR(2) NOT NULL DEFAULT 'US',
    is_active       BOOLEAN NOT NULL DEFAULT TRUE,
    metadata        JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT chk_customers_email_format CHECK (position('@' IN email) > 1)
);

CREATE TABLE IF NOT EXISTS core.categories (
    id              SERIAL PRIMARY KEY,
    slug            TEXT NOT NULL UNIQUE,
    name            TEXT NOT NULL,
    parent_id       INTEGER REFERENCES core.categories(id) ON DELETE SET NULL,
    sort_order      SMALLINT NOT NULL DEFAULT 0,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS core.products (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    sku             TEXT NOT NULL UNIQUE,
    name            TEXT NOT NULL,
    category_id     INTEGER NOT NULL REFERENCES core.categories(id) ON DELETE RESTRICT,
    unit_price_cents INTEGER NOT NULL CHECK (unit_price_cents >= 0),
    currency        CHAR(3) NOT NULL DEFAULT 'USD',
    stock_qty       INTEGER NOT NULL DEFAULT 0 CHECK (stock_qty >= 0),
    is_published    BOOLEAN NOT NULL DEFAULT TRUE,
    tags            TEXT[] NOT NULL DEFAULT '{}',
    attributes      JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS core.orders (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_number    TEXT NOT NULL UNIQUE,
    customer_id     UUID NOT NULL REFERENCES core.customers(id) ON DELETE RESTRICT,
    status          core.order_status NOT NULL DEFAULT 'pending',
    subtotal_cents  INTEGER NOT NULL DEFAULT 0 CHECK (subtotal_cents >= 0),
    tax_cents       INTEGER NOT NULL DEFAULT 0 CHECK (tax_cents >= 0),
    total_cents     INTEGER NOT NULL DEFAULT 0 CHECK (total_cents >= 0),
    currency        CHAR(3) NOT NULL DEFAULT 'USD',
    shipping_address JSONB NOT NULL DEFAULT '{}'::jsonb,
    placed_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS core.order_items (
    id              BIGSERIAL PRIMARY KEY,
    order_id        UUID NOT NULL REFERENCES core.orders(id) ON DELETE CASCADE,
    product_id      UUID NOT NULL REFERENCES core.products(id) ON DELETE RESTRICT,
    quantity        INTEGER NOT NULL CHECK (quantity > 0),
    unit_price_cents INTEGER NOT NULL CHECK (unit_price_cents >= 0),
    line_total_cents INTEGER GENERATED ALWAYS AS (quantity * unit_price_cents) STORED,
    CONSTRAINT uq_order_items_order_product UNIQUE (order_id, product_id)
);

-- Production-grade indexes (B-Tree, partial, composite, GIN, trigram)
CREATE INDEX IF NOT EXISTS idx_customers_tier_country ON core.customers (tier, country_code) WHERE is_active = TRUE;
CREATE INDEX IF NOT EXISTS idx_customers_metadata_gin ON core.customers USING GIN (metadata);

CREATE INDEX IF NOT EXISTS idx_products_category_published ON core.products (category_id, is_published);
CREATE INDEX IF NOT EXISTS idx_products_name_trgm ON core.products USING GIN (name gin_trgm_ops);
CREATE INDEX IF NOT EXISTS idx_products_tags_gin ON core.products USING GIN (tags);

CREATE INDEX IF NOT EXISTS idx_orders_customer_placed ON core.orders (customer_id, placed_at DESC);
CREATE INDEX IF NOT EXISTS idx_orders_status_placed ON core.orders (status, placed_at DESC);
CREATE INDEX IF NOT EXISTS idx_order_items_product ON core.order_items (product_id);

COMMENT ON TABLE core.customers IS 'Registered storefront customers with loyalty tiers';
COMMENT ON TABLE core.products IS 'Product catalog with inventory counts and JSONB attributes';
COMMENT ON TABLE core.orders IS 'Customer purchase orders';
COMMENT ON TABLE core.order_items IS 'Line items per order with generated line_total_cents';
