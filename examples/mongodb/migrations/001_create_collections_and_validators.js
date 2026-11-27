// Migration 001: Create collections with strict JSON Schema validation rules
const appDb = db.getSiblingDB(process.env.MONGO_APP_DB || 'shopflow');

function ensureCollection(name, validator) {
  const exists = appDb.getCollectionNames().includes(name);
  if (!exists) {
    appDb.createCollection(name, {
      validator: { $jsonSchema: validator },
      validationLevel: 'moderate',
      validationAction: 'error',
    });
    print(`[mongodb] Created collection ${name} with JSON Schema validator`);
  } else {
    appDb.runCommand({
      collMod: name,
      validator: { $jsonSchema: validator },
      validationLevel: 'moderate',
      validationAction: 'error',
    });
    print(`[mongodb] Updated validator for collection ${name}`);
  }
}

ensureCollection('catalog_products', {
  bsonType: 'object',
  required: ['sku', 'name', 'category', 'priceCents', 'currency', 'inStock'],
  properties: {
    sku: { bsonType: 'string' },
    name: { bsonType: 'string' },
    description: { bsonType: 'string' },
    category: { bsonType: 'string' },
    priceCents: { bsonType: 'int', minimum: 0 },
    currency: { bsonType: 'string', minLength: 3, maxLength: 3 },
    inStock: { bsonType: 'bool' },
    tags: { bsonType: 'array', items: { bsonType: 'string' } },
    specs: { bsonType: 'object' },
    variants: { bsonType: 'array' },
  },
});

ensureCollection('customer_profiles', {
  bsonType: 'object',
  required: ['customerId', 'email', 'fullName', 'tier'],
  properties: {
    customerId: { bsonType: 'string' },
    email: { bsonType: 'string' },
    fullName: { bsonType: 'string' },
    tier: { enum: ['standard', 'silver', 'gold', 'enterprise'] },
    preferences: { bsonType: 'object' },
    addresses: { bsonType: 'array' },
  },
});

ensureCollection('order_snapshots', {
  bsonType: 'object',
  required: ['orderNumber', 'customerId', 'status', 'totalCents', 'currency', 'items'],
  properties: {
    orderNumber: { bsonType: 'string' },
    customerId: { bsonType: 'string' },
    status: { enum: ['pending', 'confirmed', 'processing', 'shipped', 'delivered', 'cancelled', 'refunded'] },
    totalCents: { bsonType: 'int', minimum: 0 },
    currency: { bsonType: 'string' },
    items: { bsonType: 'array', minItems: 1 },
    timeline: { bsonType: 'array' },
  },
});

ensureCollection('session_logs', {
  bsonType: 'object',
  required: ['sessionId', 'createdAt', 'expiresAt'],
  properties: {
    sessionId: { bsonType: 'string' },
    customerId: { bsonType: ['string', 'null'] },
    ip: { bsonType: 'string' },
    userAgent: { bsonType: 'string' },
    createdAt: { bsonType: 'date' },
    expiresAt: { bsonType: 'date' },
  },
});
