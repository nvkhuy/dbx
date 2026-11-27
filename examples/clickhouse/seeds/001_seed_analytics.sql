-- Seed realistic analytics events & order metrics (run once on empty tables by migrate.sh)

INSERT INTO analytics.page_events
    (event_id, event_time, session_id, customer_id, event_type, page_path, country_code, device_type, latency_ms, properties)
VALUES
    ('a1000000-0000-4000-8000-000000000001', '2026-11-18 14:10:00.120', 'sess_us_001', '11111111-1111-4111-8111-111111111101', 'page_view',       '/products/sf-kb-pro-01', 'US', 'desktop', 42, '{"referrer":"direct"}'),
    ('a1000000-0000-4000-8000-000000000002', '2026-11-18 14:15:12.450', 'sess_us_001', '11111111-1111-4111-8111-111111111101', 'add_to_cart',     '/products/sf-kb-pro-01', 'US', 'desktop', 58, '{"sku":"SF-KB-PRO-01","qty":1}'),
    ('a1000000-0000-4000-8000-000000000003', '2026-11-18 14:19:03.010', 'sess_us_001', '11111111-1111-4111-8111-111111111101', 'checkout_start',  '/checkout',              'US', 'desktop', 95, '{"items":2}'),
    ('a1000000-0000-4000-8000-000000000004', '2026-11-18 14:22:00.890', 'sess_us_001', '11111111-1111-4111-8111-111111111101', 'order_completed', '/checkout/confirmation', 'US', 'desktop', 132, '{"order_number":"ORD-2026-10001"}'),
    ('a1000000-0000-4000-8000-000000000005', '2026-11-21 09:01:10.000', 'sess_gb_002', '11111111-1111-4111-8111-111111111102', 'page_view',       '/products/sf-hd-anc-02', 'GB', 'mobile',  76, '{"referrer":"search"}'),
    ('a1000000-0000-4000-8000-000000000006', '2026-11-21 09:08:41.220', 'sess_gb_002', '11111111-1111-4111-8111-111111111102', 'add_to_cart',     '/products/sf-hd-anc-02', 'GB', 'mobile',  64, '{"sku":"SF-HD-ANC-02","qty":1}'),
    ('a1000000-0000-4000-8000-000000000007', '2026-11-21 09:15:00.510', 'sess_gb_002', '11111111-1111-4111-8111-111111111102', 'order_completed', '/checkout/confirmation', 'GB', 'mobile',  118, '{"order_number":"ORD-2026-10002"}'),
    ('a1000000-0000-4000-8000-000000000008', '2026-11-24 11:25:00.000', 'sess_sg_003', '11111111-1111-4111-8111-111111111103', 'page_view',       '/products/sf-ssd-2t-04', 'SG', 'desktop', 39, '{"referrer":"newsletter"}'),
    ('a1000000-0000-4000-8000-000000000009', '2026-11-24 11:30:11.000', 'sess_sg_003', '11111111-1111-4111-8111-111111111103', 'add_to_cart',     '/products/sf-ssd-2t-04', 'SG', 'desktop', 52, '{"sku":"SF-SSD-2T-04","qty":2}'),
    ('a1000000-0000-4000-8000-000000000010', '2026-11-24 11:40:00.000', 'sess_sg_003', '11111111-1111-4111-8111-111111111103', 'order_completed', '/checkout/confirmation', 'SG', 'desktop', 108, '{"order_number":"ORD-2026-10003"}'),
    ('a1000000-0000-4000-8000-000000000011', '2026-11-26 02:51:00.000', 'sess_jp_004', '11111111-1111-4111-8111-111111111104', 'page_view',       '/products/sf-mt-4k-06',  'JP', 'desktop', 48, '{"referrer":"partner"}'),
    ('a1000000-0000-4000-8000-000000000012', '2026-11-27 08:30:00.000', 'sess_de_005', NULL,                                   'page_view',       '/categories/workstation','DE', 'mobile',  84, '{"referrer":"social"}');

INSERT INTO analytics.order_metrics
    (order_id, order_number, order_date, placed_at, customer_tier, country_code, category_slug, currency, items_count, gross_cents, tax_cents, status)
VALUES
    ('33333333-3333-4333-8333-333333333301', 'ORD-2026-10001', '2026-11-18', '2026-11-18 14:22:00.000', 'enterprise', 'US', 'workstation', 'USD', 2, 78800,  6304,  'delivered'),
    ('33333333-3333-4333-8333-333333333302', 'ORD-2026-10002', '2026-11-21', '2026-11-21 09:15:00.000', 'gold',       'GB', 'audio',       'USD', 2, 42800,  3424,  'shipped'),
    ('33333333-3333-4333-8333-333333333303', 'ORD-2026-10003', '2026-11-24', '2026-11-24 11:40:00.000', 'silver',     'SG', 'networking',  'USD', 2, 35800,  2864,  'processing'),
    ('33333333-3333-4333-8333-333333333304', 'ORD-2026-10004', '2026-11-26', '2026-11-26 03:05:00.000', 'gold',       'JP', 'workstation', 'USD', 1, 59900,  4792,  'confirmed'),
    ('33333333-3333-4333-8333-333333333305', 'ORD-2026-10005', '2026-11-27', '2026-11-27 08:50:00.000', 'standard',   'DE', 'workstation', 'USD', 2, 28800,  2304,  'pending'),
    ('33333333-3333-4333-8333-333333333306', 'ORD-2026-10006', '2026-11-20', '2026-11-20 17:10:00.000', 'enterprise', 'CA', 'workstation', 'USD', 3, 144700, 11576, 'delivered');
