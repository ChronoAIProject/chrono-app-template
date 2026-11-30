import { MongoClient } from 'mongodb';

// Keep the pool idle until a discussion or organization grant actually needs storage.
export function discussionMongo(env) {
  const uri = env.MONGODB_URI || 'mongodb://127.0.0.1:27018/chrono_app';
  const client = new MongoClient(uri, { maxPoolSize: 8, maxIdleTimeMS: 60000, serverSelectionTimeoutMS: 3500 });
  const db = client.db(env.MONGODB_DATABASE || undefined);
  const database = async () => { await client.connect(); return db; };
  const collection = db.collection('discussionThreads');
  let indexes;
  return {
    database,
    async threads() {
      indexes ??= collection.createIndexes([
        { key: { visibility: 1, _id: -1 }, name: 'public_feed' },
        { key: { ownerType: 1, ownerId: 1, _id: -1 }, name: 'owner_feed' },
      ]).catch(error => { indexes = undefined; throw error; });
      await indexes;
      return collection;
    },
    close: () => client.close(),
  };
}
