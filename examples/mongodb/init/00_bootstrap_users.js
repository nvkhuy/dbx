// Bootstrap least-privilege MongoDB users in shopflow database
const appDbName = process.env.MONGO_APP_DB || 'shopflow';
const appUser = process.env.MONGO_APP_USER || 'dbx_app';
const appPassword = process.env.MONGO_APP_PASSWORD || 'DbxMongoApp_2026';
const roUser = process.env.MONGO_READONLY_USER || 'dbx_readonly';
const roPassword = process.env.MONGO_READONLY_PASSWORD || 'DbxMongoRead_2026';

const appDb = db.getSiblingDB(appDbName);

function upsertUser(user, pwd, roles) {
  const existing = appDb.getUser(user);
  if (existing) {
    appDb.updateUser(user, { pwd, roles });
    print(`[mongodb] Updated user ${user} in ${appDbName}`);
  } else {
    appDb.createUser({ user, pwd, roles });
    print(`[mongodb] Created user ${user} in ${appDbName}`);
  }
}

upsertUser(appUser, appPassword, [{ role: 'readWrite', db: appDbName }]);
upsertUser(roUser, roPassword, [{ role: 'read', db: appDbName }]);
