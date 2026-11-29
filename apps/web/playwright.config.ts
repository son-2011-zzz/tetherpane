import { defineConfig } from '@playwright/test';
import { randomBytes } from 'node:crypto';
import path from 'node:path';

const port = process.env.PLAYWRIGHT_PORT || '31427';
const baseURL = `http://127.0.0.1:${port}`;

export default defineConfig({
  testDir: path.resolve(__dirname, 'e2e'),
  outputDir: path.resolve(__dirname, 'test-results'),
  workers: 1,
  timeout: 75_000,
  expect: { timeout: 10_000 },
  reporter: 'list',
  use: { baseURL, trace: 'retain-on-failure' },
  projects: [
    { name: 'desktop', use: { viewport: { width: 1440, height: 900 } } },
    {
      name: 'mobile',
      use: { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true },
    },
  ],
  webServer: {
    command: `node node_modules/next/dist/bin/next dev --hostname 127.0.0.1 --port ${port}`,
    cwd: path.resolve(__dirname),
    url: baseURL,
    timeout: 120_000,
    env: {
      NEXT_TELEMETRY_DISABLED: '1',
      NEXT_PUBLIC_APP_URL: baseURL,
      TETHERPANE_E2E: '1',
      TETHERPANE_DEV_STORE_FILE: '',
      DATABASE_URL: '',
      STRIPE_SECRET_KEY: '',
      STRIPE_WEBHOOK_SECRET: randomBytes(32).toString('hex'),
      SESSION_COOKIE_SECRET: randomBytes(32).toString('hex'),
    },
  },
});
