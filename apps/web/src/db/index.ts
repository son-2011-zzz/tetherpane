import { drizzle } from 'drizzle-orm/postgres-js';
import postgres from 'postgres';
import * as schema from './schema';

const globalForDb = globalThis as unknown as {
  __tetherpanePgClient?: ReturnType<typeof postgres>;
  __tetherpaneDb?: ReturnType<typeof drizzle<typeof schema>>;
};

export function getPostgresDb() {
  const url = process.env.DATABASE_URL;
  if (!url) return null;
  if (!globalForDb.__tetherpaneDb) {
    const client = postgres(url, { prepare: false, max: 5 });
    globalForDb.__tetherpanePgClient = client;
    globalForDb.__tetherpaneDb = drizzle(client, { schema });
  }
  return globalForDb.__tetherpaneDb;
}

export { schema };
