-- Migration 001: Initialize extensions, schemas, custom enum types, and migration tracking
-- Domain: ShopFlow E-Commerce Platform

CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE EXTENSION IF NOT EXISTS pg_trgm;

-- Logical domain schemas
CREATE SCHEMA IF NOT EXISTS core;
CREATE SCHEMA IF NOT EXISTS billing;
CREATE SCHEMA IF NOT EXISTS audit;

COMMENT ON SCHEMA core IS 'Core e-commerce entities: customers, catalog, and orders';
COMMENT ON SCHEMA billing IS 'Payment transactions, invoices, and financial reporting';
COMMENT ON SCHEMA audit IS 'Partitioned audit trail and change logs';

-- Custom enum types
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace WHERE t.typname = 'order_status' AND n.nspname = 'core') THEN
        CREATE TYPE core.order_status AS ENUM (
            'pending',
            'confirmed',
            'processing',
            'shipped',
            'delivered',
            'cancelled',
            'refunded'
        );
    END IF;

    IF NOT EXISTS (SELECT 1 FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace WHERE t.typname = 'payment_status' AND n.nspname = 'billing') THEN
        CREATE TYPE billing.payment_status AS ENUM (
            'authorized',
            'captured',
            'failed',
            'refunded',
            'voided'
        );
    END IF;

    IF NOT EXISTS (SELECT 1 FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace WHERE t.typname = 'customer_tier' AND n.nspname = 'core') THEN
        CREATE TYPE core.customer_tier AS ENUM ('standard', 'silver', 'gold', 'enterprise');
    END IF;
END
$$;
