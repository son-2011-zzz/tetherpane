import { drizzle } from 'drizzle-orm/postgres-js';
import postgres from 'postgres';
import * as schema from './schema';

const globalForDb = globalThis as unknown as {
  __stagedeskPgClient?: ReturnType<typeof postgres>;
  __stagedeskDb?: ReturnType<typeof drizzle<typeof schema>>;
};

export function getPostgresDb() {
  const url = process.env.DATABASE_URL;
  if (!url) return null;
  if (!globalForDb.__stagedeskDb) {
    const client = postgres(url, { prepare: false, max: 5 });
    globalForDb.__stagedeskPgClient = client;
    globalForDb.__stagedeskDb = drizzle(client, { schema });
  }
  return globalForDb.__stagedeskDb;
}

export { schema };
