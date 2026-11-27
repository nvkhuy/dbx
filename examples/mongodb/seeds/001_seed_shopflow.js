// Idempotent realistic ShopFlow seed documents for MongoDB
const appDb = db.getSiblingDB(process.env.MONGO_APP_DB || 'shopflow');

const products = [
  {
    sku: 'SF-KB-PRO-01',
    name: 'Tactile Mechanical Keyboard 75%',
    description: 'Hot-swappable aluminum 75% mechanical keyboard with tri-mode wireless and tactile switches.',
    category: 'workstation',
    priceCents: Int32(18900),
    currency: 'USD',
    inStock: true,
    tags: ['keyboard', 'mechanical', 'wireless', 'hot-swap'],
    specs: { layout: '75%', switchType: 'Tactile 55g', batteryHours: 180, connectivity: ['USB-C', 'Bluetooth 5.3', '2.4GHz'] },
    variants: [
      { color: 'Space Gray', skuSuffix: 'GRY', stock: 24 },
      { color: 'Silver', skuSuffix: 'SLV', stock: 18 },
    ],
    updatedAt: new Date('2026-11-26T10:00:00Z'),
  },
  {
    sku: 'SF-HD-ANC-02',
    name: 'Studio ANC Wireless Headphones',
    description: 'Adaptive noise cancelling wireless over-ear headphones tuned for studio monitoring.',
    category: 'audio',
    priceCents: Int32(32900),
    currency: 'USD',
    inStock: true,
    tags: ['audio', 'anc', 'bluetooth', 'studio'],
    specs: { driverMm: 40, codecs: ['AAC', 'LDAC', 'aptX Adaptive'], weightGrams: 254, batteryHours: 45 },
    variants: [
      { color: 'Matte Black', skuSuffix: 'BLK', stock: 16 },
      { color: 'Sandstone', skuSuffix: 'SND', stock: 12 },
    ],
    updatedAt: new Date('2026-11-26T10:05:00Z'),
  },
  {
    sku: 'SF-DK-TB4-03',
    name: 'Thunderbolt 4 Pro Dock',
    description: '11-port Thunderbolt 4 docking station with 96W host charging and dual 4K display support.',
    category: 'workstation',
    priceCents: Int32(24900),
    currency: 'USD',
    inStock: true,
    tags: ['dock', 'thunderbolt', 'usb-c', 'workstation'],
    specs: { ports: 11, powerDeliveryWatts: 96, maxDisplays: 2, ethernetGbps: 2.5 },
    variants: [{ color: 'Anodized Slate', skuSuffix: 'SLT', stock: 19 }],
    updatedAt: new Date('2026-11-26T10:10:00Z'),
  },
  {
    sku: 'SF-SSD-2T-04',
    name: 'NVMe External SSD 2TB',
    description: 'Rugged USB4 portable NVMe solid state drive with hardware AES-256 encryption.',
    category: 'networking',
    priceCents: Int32(17900),
    currency: 'USD',
    inStock: true,
    tags: ['storage', 'nvme', 'usb4', 'encrypted'],
    specs: { capacityGb: 2048, readMbps: 3800, writeMbps: 3200, ipRating: 'IP65' },
    variants: [{ color: 'Graphite', skuSuffix: 'GRP', stock: 64 }],
    updatedAt: new Date('2026-11-26T10:15:00Z'),
  },
  {
    sku: 'SF-MT-4K-06',
    name: '27-inch 4K IPS Reference Monitor',
    description: 'Factory-calibrated 27-inch 4K 120Hz IPS monitor with 100% sRGB and 98% DCI-P3 coverage.',
    category: 'workstation',
    priceCents: Int32(59900),
    currency: 'USD',
    inStock: true,
    tags: ['monitor', '4k', '120hz', 'color-accurate'],
    specs: { resolution: '3840x2160', refreshHz: 120, panel: 'IPS Black', usbCPowerWatts: 90 },
    variants: [{ color: 'Matte Silver', skuSuffix: 'SLV', stock: 14 }],
    updatedAt: new Date('2026-11-26T10:20:00Z'),
  },
];

for (const doc of products) {
  appDb.catalog_products.updateOne({ sku: doc.sku }, { $set: doc }, { upsert: true });
}

const customers = [
  {
    customerId: '11111111-1111-4111-8111-111111111101',
    email: 'alice.chen@shopflow.local',
    fullName: 'Alice Chen',
    tier: 'enterprise',
    preferences: { theme: 'dark', currency: 'USD', marketingEmails: true, locale: 'en-US' },
    addresses: [{ label: 'HQ', street: '548 Market St', city: 'San Francisco', country: 'US', postal: '94107', isDefault: true }],
  },
  {
    customerId: '11111111-1111-4111-8111-111111111102',
    email: 'marcus.silva@shopflow.local',
    fullName: 'Marcus Silva',
    tier: 'gold',
    preferences: { theme: 'system', currency: 'GBP', marketingEmails: true, locale: 'en-GB' },
    addresses: [{ label: 'Studio', street: '14 Shoreditch High St', city: 'London', country: 'GB', postal: 'EC2A 4NE', isDefault: true }],
  },
  {
    customerId: '11111111-1111-4111-8111-111111111103',
    email: 'priya.patel@shopflow.local',
    fullName: 'Priya Patel',
    tier: 'silver',
    preferences: { theme: 'light', currency: 'SGD', marketingEmails: false, locale: 'en-SG' },
    addresses: [{ label: 'Office', street: '10 Marina Blvd', city: 'Singapore', country: 'SG', postal: '048616', isDefault: true }],
  },
];

for (const doc of customers) {
  appDb.customer_profiles.updateOne({ email: doc.email }, { $set: doc }, { upsert: true });
}

const orders = [
  {
    orderNumber: 'ORD-2026-10001',
    customerId: '11111111-1111-4111-8111-111111111101',
    status: 'delivered',
    totalCents: Int32(85104),
    currency: 'USD',
    placedAt: new Date('2026-11-18T14:22:00Z'),
    items: [
      { sku: 'SF-KB-PRO-01', name: 'Tactile Mechanical Keyboard 75%', qty: 1, unitPriceCents: 18900 },
      { sku: 'SF-MT-4K-06', name: '27-inch 4K IPS Reference Monitor', qty: 1, unitPriceCents: 59900 },
    ],
    timeline: [
      { status: 'pending', at: new Date('2026-11-18T14:22:00Z') },
      { status: 'confirmed', at: new Date('2026-11-18T14:22:30Z') },
      { status: 'shipped', at: new Date('2026-11-19T08:10:00Z'), carrier: 'FedEx', tracking: 'FX900112233' },
      { status: 'delivered', at: new Date('2026-11-21T16:45:00Z') },
    ],
  },
  {
    orderNumber: 'ORD-2026-10002',
    customerId: '11111111-1111-4111-8111-111111111102',
    status: 'shipped',
    totalCents: Int32(46224),
    currency: 'USD',
    placedAt: new Date('2026-11-21T09:15:00Z'),
    items: [
      { sku: 'SF-HD-ANC-02', name: 'Studio ANC Wireless Headphones', qty: 1, unitPriceCents: 32900 },
      { sku: 'SF-MS-ERG-05', name: 'Precision Wireless Mouse', qty: 1, unitPriceCents: 9900 },
    ],
    timeline: [
      { status: 'pending', at: new Date('2026-11-21T09:15:00Z') },
      { status: 'confirmed', at: new Date('2026-11-21T09:15:45Z') },
      { status: 'shipped', at: new Date('2026-11-22T11:00:00Z'), carrier: 'DHL', tracking: 'DHL77889900' },
    ],
  },
];

for (const doc of orders) {
  appDb.order_snapshots.updateOne({ orderNumber: doc.orderNumber }, { $set: doc }, { upsert: true });
}

const now = new Date();
const expires = new Date(now.getTime() + 7 * 24 * 60 * 60 * 1000);
appDb.session_logs.updateOne(
  { sessionId: 'sess_us_001' },
  {
    $set: {
      sessionId: 'sess_us_001',
      customerId: '11111111-1111-4111-8111-111111111101',
      ip: '10.24.0.14',
      userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_7)',
      createdAt: now,
      expiresAt: expires,
    },
  },
  { upsert: true }
);

print('[mongodb] Seed documents upserted successfully.');
