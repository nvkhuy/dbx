// Migration 002: Create production unique, compound, text, and TTL indexes
const appDb = db.getSiblingDB(process.env.MONGO_APP_DB || 'shopflow');

appDb.catalog_products.createIndex({ sku: 1 }, { unique: true, name: 'uq_catalog_sku' });
appDb.catalog_products.createIndex({ category: 1, inStock: 1, priceCents: 1 }, { name: 'idx_catalog_cat_stock_price' });
appDb.catalog_products.createIndex({ name: 'text', description: 'text', tags: 'text' }, { name: 'idx_catalog_fulltext' });

appDb.customer_profiles.createIndex({ email: 1 }, { unique: true, name: 'uq_customer_email' });
appDb.customer_profiles.createIndex({ customerId: 1 }, { unique: true, name: 'uq_customer_id' });
appDb.customer_profiles.createIndex({ tier: 1, 'addresses.country': 1 }, { name: 'idx_customer_tier_country' });

appDb.order_snapshots.createIndex({ orderNumber: 1 }, { unique: true, name: 'uq_order_number' });
appDb.order_snapshots.createIndex({ customerId: 1, placedAt: -1 }, { name: 'idx_order_customer_date' });
appDb.order_snapshots.createIndex({ status: 1, placedAt: -1 }, { name: 'idx_order_status_date' });

appDb.session_logs.createIndex({ sessionId: 1 }, { unique: true, name: 'uq_session_id' });
appDb.session_logs.createIndex({ expiresAt: 1 }, { expireAfterSeconds: 0, name: 'ttl_session_expires_at' });

print('[mongodb] Created indexes successfully.');
