-- Idempotent realistic seed data for ShopFlow PostgreSQL database

INSERT INTO core.customers (id, email, full_name, tier, country_code, metadata) VALUES
    ('11111111-1111-4111-8111-111111111101', 'alice.chen@shopflow.local', 'Alice Chen', 'enterprise', 'US', '{"segment": "b2b", "preferred_channel": "web", "newsletter": true}'),
    ('11111111-1111-4111-8111-111111111102', 'marcus.silva@shopflow.local', 'Marcus Silva', 'gold', 'GB', '{"segment": "prosumer", "preferred_channel": "mobile", "newsletter": true}'),
    ('11111111-1111-4111-8111-111111111103', 'priya.patel@shopflow.local', 'Priya Patel', 'silver', 'SG', '{"segment": "retail", "preferred_channel": "web", "newsletter": false}'),
    ('11111111-1111-4111-8111-111111111104', 'kenji.sato@shopflow.local', 'Kenji Sato', 'gold', 'JP', '{"segment": "prosumer", "preferred_channel": "api", "newsletter": true}'),
    ('11111111-1111-4111-8111-111111111105', 'elena.rodriguez@shopflow.local', 'Elena Rodriguez', 'standard', 'DE', '{"segment": "retail", "preferred_channel": "mobile", "newsletter": false}'),
    ('11111111-1111-4111-8111-111111111106', 'noah.brooks@shopflow.local', 'Noah Brooks', 'enterprise', 'CA', '{"segment": "b2b", "preferred_channel": "web", "newsletter": true}')
ON CONFLICT (email) DO NOTHING;

INSERT INTO core.categories (id, slug, name, parent_id, sort_order) VALUES
    (1, 'electronics', 'Electronics', NULL, 10),
    (2, 'audio', 'Audio & Headphones', 1, 11),
    (3, 'workstation', 'Workstation Gear', 1, 12),
    (4, 'accessories', 'Accessories', NULL, 20),
    (5, 'networking', 'Networking & Storage', 1, 13)
ON CONFLICT (slug) DO NOTHING;

SELECT setval(pg_get_serial_sequence('core.categories', 'id'), COALESCE((SELECT MAX(id) FROM core.categories), 1), true);

INSERT INTO core.products (id, sku, name, category_id, unit_price_cents, currency, stock_qty, tags, attributes) VALUES
    ('22222222-2222-4222-8222-222222222201', 'SF-KB-PRO-01', 'Tactile Mechanical Keyboard 75%', 3, 18900, 'USD', 42, ARRAY['keyboard', 'mechanical', 'wireless'], '{"switch": "tactile", "layout": "75%", "battery_hours": 180}'),
    ('22222222-2222-4222-8222-222222222202', 'SF-HD-ANC-02', 'Studio ANC Wireless Headphones', 2, 32900, 'USD', 28, ARRAY['audio', 'anc', 'bluetooth'], '{"driver_mm": 40, "codec": ["AAC", "LDAC"], "weight_g": 254}'),
    ('22222222-2222-4222-8222-222222222203', 'SF-DK-TB4-03', 'Thunderbolt 4 Pro Dock', 3, 24900, 'USD', 19, ARRAY['dock', 'thunderbolt', 'usb-c'], '{"ports": 11, "power_delivery_w": 96, "displays": 2}'),
    ('22222222-2222-4222-8222-222222222204', 'SF-SSD-2T-04', 'NVMe External SSD 2TB', 5, 17900, 'USD', 64, ARRAY['storage', 'nvme', 'usb4'], '{"read_mbps": 3800, "write_mbps": 3200, "encryption": "AES-256"}'),
    ('22222222-2222-4222-8222-222222222205', 'SF-MS-ERG-05', 'Precision Wireless Mouse', 4, 9900, 'USD', 110, ARRAY['mouse', 'ergonomic', 'wireless'], '{"dpi_max": 8000, "buttons": 7, "charging": "usb-c"}'),
    ('22222222-2222-4222-8222-222222222206', 'SF-MT-4K-06', '27-inch 4K IPS Reference Monitor', 3, 59900, 'USD', 14, ARRAY['monitor', '4k', 'color-accurate'], '{"resolution": "3840x2160", "refresh_hz": 120, "srgb_pct": 100}')
ON CONFLICT (sku) DO NOTHING;

INSERT INTO core.orders (id, order_number, customer_id, status, subtotal_cents, tax_cents, total_cents, currency, shipping_address, placed_at) VALUES
    ('33333333-3333-4333-8333-333333333301', 'ORD-2026-10001', '11111111-1111-4111-8111-111111111101', 'delivered', 78800, 6304, 85104, 'USD', '{"city": "San Francisco", "country": "US", "postal": "94107"}', '2026-11-18 14:22:00+00'),
    ('33333333-3333-4333-8333-333333333302', 'ORD-2026-10002', '11111111-1111-4111-8111-111111111102', 'shipped', 42800, 3424, 46224, 'USD', '{"city": "London", "country": "GB", "postal": "EC2A 4NE"}', '2026-11-21 09:15:00+00'),
    ('33333333-3333-4333-8333-333333333303', 'ORD-2026-10003', '11111111-1111-4111-8111-111111111103', 'processing', 35800, 2864, 38664, 'USD', '{"city": "Singapore", "country": "SG", "postal": "048616"}', '2026-11-24 11:40:00+00'),
    ('33333333-3333-4333-8333-333333333304', 'ORD-2026-10004', '11111111-1111-4111-8111-111111111104', 'confirmed', 59900, 4792, 64692, 'USD', '{"city": "Tokyo", "country": "JP", "postal": "150-0002"}', '2026-11-26 03:05:00+00'),
    ('33333333-3333-4333-8333-333333333305', 'ORD-2026-10005', '11111111-1111-4111-8111-111111111105', 'pending', 28800, 2304, 31104, 'USD', '{"city": "Berlin", "country": "DE", "postal": "10115"}', '2026-11-27 08:50:00+00'),
    ('33333333-3333-4333-8333-333333333306', 'ORD-2026-10006', '11111111-1111-4111-8111-111111111106', 'delivered', 144700, 11576, 156276, 'USD', '{"city": "Toronto", "country": "CA", "postal": "M5V 2T6"}', '2026-11-20 17:10:00+00')
ON CONFLICT (order_number) DO NOTHING;

INSERT INTO core.order_items (order_id, product_id, quantity, unit_price_cents) VALUES
    ('33333333-3333-4333-8333-333333333301', '22222222-2222-4222-8222-222222222201', 1, 18900),
    ('33333333-3333-4333-8333-333333333301', '22222222-2222-4222-8222-222222222206', 1, 59900),
    ('33333333-3333-4333-8333-333333333302', '22222222-2222-4222-8222-222222222202', 1, 32900),
    ('33333333-3333-4333-8333-333333333302', '22222222-2222-4222-8222-222222222205', 1, 9900),
    ('33333333-3333-4333-8333-333333333303', '22222222-2222-4222-8222-222222222204', 2, 17900),
    ('33333333-3333-4333-8333-333333333304', '22222222-2222-4222-8222-222222222206', 1, 59900),
    ('33333333-3333-4333-8333-333333333305', '22222222-2222-4222-8222-222222222201', 1, 18900),
    ('33333333-3333-4333-8333-333333333305', '22222222-2222-4222-8222-222222222205', 1, 9900),
    ('33333333-3333-4333-8333-333333333306', '22222222-2222-4222-8222-222222222203', 1, 24900),
    ('33333333-3333-4333-8333-333333333306', '22222222-2222-4222-8222-222222222206', 2, 59900)
ON CONFLICT (order_id, product_id) DO NOTHING;

INSERT INTO billing.payments (id, order_id, provider, provider_ref, status, amount_cents, currency, captured_at) VALUES
    ('44444444-4444-4444-8444-444444444401', '33333333-3333-4333-8333-333333333301', 'stripe', 'pi_3QShopFlow0001', 'captured', 85104, 'USD', '2026-11-18 14:22:30+00'),
    ('44444444-4444-4444-8444-444444444402', '33333333-3333-4333-8333-333333333302', 'stripe', 'pi_3QShopFlow0002', 'captured', 46224, 'USD', '2026-11-21 09:15:45+00'),
    ('44444444-4444-4444-8444-444444444403', '33333333-3333-4333-8333-333333333303', 'adyen',  'ady_99ShopFlow0003', 'captured', 38664, 'USD', '2026-11-24 11:41:00+00'),
    ('44444444-4444-4444-8444-444444444404', '33333333-3333-4333-8333-333333333304', 'stripe', 'pi_3QShopFlow0004', 'authorized', 64692, 'USD', NULL),
    ('44444444-4444-4444-8444-444444444406', '33333333-3333-4333-8333-333333333306', 'stripe', 'pi_3QShopFlow0006', 'captured', 156276, 'USD', '2026-11-20 17:10:20+00')
ON CONFLICT (provider_ref) DO NOTHING;

INSERT INTO billing.invoices (id, invoice_number, order_id, payment_id, issued_at, due_at, paid_at, total_cents, currency) VALUES
    ('55555555-5555-4555-8555-555555555501', 'INV-2026-10001', '33333333-3333-4333-8333-333333333301', '44444444-4444-4444-8444-444444444401', '2026-11-18 14:23:00+00', '2026-12-18 14:23:00+00', '2026-11-18 14:22:30+00', 85104, 'USD'),
    ('55555555-5555-4555-8555-555555555502', 'INV-2026-10002', '33333333-3333-4333-8333-333333333302', '44444444-4444-4444-8444-444444444402', '2026-11-21 09:16:00+00', '2026-12-21 09:16:00+00', '2026-11-21 09:15:45+00', 46224, 'USD'),
    ('55555555-5555-4555-8555-555555555503', 'INV-2026-10003', '33333333-3333-4333-8333-333333333303', '44444444-4444-4444-8444-444444444403', '2026-11-24 11:42:00+00', '2026-12-24 11:42:00+00', '2026-11-24 11:41:00+00', 38664, 'USD'),
    ('55555555-5555-4555-8555-555555555504', 'INV-2026-10004', '33333333-3333-4333-8333-333333333304', '44444444-4444-4444-8444-444444444404', '2026-11-26 03:06:00+00', '2026-12-26 03:06:00+00', NULL, 64692, 'USD'),
    ('55555555-5555-4555-8555-555555555506', 'INV-2026-10006', '33333333-3333-4333-8333-333333333306', '44444444-4444-4444-8444-444444444406', '2026-11-20 17:11:00+00', '2026-12-20 17:11:00+00', '2026-11-20 17:10:20+00', 156276, 'USD')
ON CONFLICT (invoice_number) DO NOTHING;

REFRESH MATERIALIZED VIEW billing.mv_customer_ltv;
