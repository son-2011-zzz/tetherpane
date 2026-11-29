import AxeBuilder from '@axe-core/playwright';
import { expect, test as base, type Page } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { mkdir } from 'node:fs/promises';
import path from 'node:path';

const api = '/api/v1';
const password = 'TetherPane-QA!2026';
const text = 'Xin chào Thế giới 你好';

const test = base.extend<{ browserHealth: void }>({
  browserHealth: [async ({ page }, use) => {
    const errors: string[] = [];
    page.on('console', (msg) => {
      if (msg.type() === 'error') errors.push(msg.text());
    });
    page.on('pageerror', (error) => errors.push(error.message));
    page.on('response', (res) => {
      if (res.status() >= 500) errors.push(`${res.status()} ${res.url()}`);
    });
    await use();
    expect(errors, 'browser console errors, uncaught exceptions and HTTP 5xx').toEqual([]);
  }, { auto: true }],
});

async function checkLayoutAndAxe(page: Page) {
  const width = await page.evaluate(() => ({
    viewport: document.documentElement.clientWidth,
    content: document.documentElement.scrollWidth,
  }));
  expect(width.viewport, 'CSS viewport width').toBe(page.viewportSize()?.width);
  expect(width.content, 'document horizontal overflow').toBeLessThanOrEqual(width.viewport);

  const { violations } = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
  expect(violations.filter(({ impact }) => impact === 'critical' || impact === 'serious')
    .map(({ id, nodes }) => ({ id, nodes: nodes.map(({ target, failureSummary }) => ({ target, failureSummary })) })))
    .toEqual([]);
}

const screens = [
  { route: '/', screenshot: 'S13' },
  { route: '/pricing' },
  { route: '/login', heading: 'Sign in to TetherPane' },
  { route: '/signup', heading: 'Create your TetherPane workspace' },
  { route: '/dashboard', heading: 'Account Dashboard', screenshot: 'S14', signedIn: true },
  { route: '/billing', heading: 'Billing & Subscription', screenshot: 'S15', signedIn: true },
  { route: '/account', heading: 'Account & Privacy Settings', screenshot: 'S16', signedIn: true },
  { route: '/design' },
  { route: '/preview-stream' },
  { route: '/privacy' },
  { route: '/terms' },
];

for (const screen of screens) {
  test(`${screen.route} renders without overflow or accessibility errors`, async ({ page }, testInfo) => {
    if (screen.signedIn) {
      const session = await page.request.post(`${api}/auth/session`, { data: {
        mode: 'signin', email: 'alex@tetherpane.com', password: 'TetherPaneDemo2026!',
      } });
      expect(session.ok()).toBe(true);
    }
    const response = await page.goto(screen.route);
    expect(response?.status()).toBe(200);
    await expect(page.getByRole('main').getByRole('heading', screen.heading
      ? { name: screen.heading, exact: true } : { level: 1 })).toBeVisible();
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    await checkLayoutAndAxe(page);

    if (screen.screenshot && testInfo.project.name === 'desktop') {
      const directory = path.resolve(__dirname, '../../../replica/clone-screens');
      await mkdir(directory, { recursive: true });
      await page.screenshot({ path: path.join(directory, `${screen.screenshot}.png`), fullPage: true,
        animations: 'disabled' });
    }
  });
}

async function signup(page: Page) {
  const email = `qa-${randomUUID().slice(0, 8)}@example.test`;
  await page.goto('/signup');
  await page.getByLabel('Display name').fill('QA Workspace');
  await page.getByLabel('Email address').fill(email);
  await page.getByLabel('Password', { exact: true }).fill(password);
  await page.getByRole('button', { name: 'Create account' }).click();
  await expect(page.getByRole('heading', { name: 'Account Dashboard' })).toBeVisible();
  return email;
}

async function registerPair(page: Page) {
  const hostResponse = await page.request.post(`${api}/hosts/register`, { data: {
    name: 'QA Workstation', hardware_fp_hash: randomUUID(),
  } });
  expect(hostResponse.status()).toBe(201);
  const { host } = await hostResponse.json();
  const deviceResponse = await page.request.post(`${api}/devices/register`, { data: {
    device_name: 'QA Tablet', host_id: host.id, public_key_fp: randomUUID(),
  } });
  expect(deviceResponse.status()).toBe(201);
  const { device } = await deviceResponse.json();
  return { host, device };
}

test('F05 signup, sign in, Free gates, checkout, customer portal and cancellation', async ({ page }) => {
  const email = await signup(page);
  await page.goto('/account');
  await page.getByRole('button', { name: 'Sign out' }).click();
  await expect(page).toHaveURL(/\/login$/);
  await page.getByLabel('Email address').fill(email);
  await page.getByLabel('Password', { exact: true }).fill(password);
  await page.getByRole('button', { name: 'Sign in', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Account Dashboard' })).toBeVisible();

  const { host, device } = await registerPair(page);
  const overCap = await page.request.post(`${api}/hosts/register`, { data: {
    name: 'Second PC', hardware_fp_hash: randomUUID(),
  } });
  expect(overCap.status()).toBe(403);
  expect((await overCap.json()).error).toBeTruthy();
  const relayGate = await page.request.post(`${api}/relay/sessions`, { data: {
    host_id: host.id, client_device_id: device.id,
  } });
  expect(relayGate.status()).toBe(403);
  expect((await relayGate.json()).error).toBe('plan_gated_relay');

  await page.goto('/billing');
  await expect(page.getByRole('heading', { name: 'TetherPane Free' })).toBeVisible();
  const checkout = page.waitForResponse((res) => res.url().endsWith('/stripe/checkout'));
  await page.getByRole('button', { name: 'Switch to Pro' }).click();
  expect(await (await checkout).json()).toMatchObject({ mode: 'sandbox_simulated' });
  await expect(page.getByRole('heading', { name: 'TetherPane Pro' })).toBeVisible();
  const portal = page.waitForResponse((res) => res.url().endsWith('/stripe/portal'));
  await page.getByRole('button', { name: 'Stripe Customer Portal' }).click();
  expect(await (await portal).json()).toMatchObject({ mode: 'sandbox_simulated' });
  await expect(page.getByText('Stripe Customer Portal (Sandbox)')).toBeVisible();
  await page.getByRole('button', { name: 'Cancel to Free' }).click();
  await expect(page.getByRole('heading', { name: 'TetherPane Free' })).toBeVisible();
});

test('F07 Premium Device Lock can be toggled and the device revoked', async ({ page }) => {
  await signup(page);
  const { device } = await registerPair(page);
  await page.goto('/dashboard');
  await expect(page.getByText('Hardware-bound Device Lock requires Premium or Ultra')).toBeVisible();
  const upgrade = await page.request.post(`${api}/billing/stripe/checkout`, {
    data: { tier: 'premium', interval: 'month' },
  });
  expect(upgrade.ok()).toBe(true);
  await page.reload();
  await page.getByRole('button', { name: 'Enable Device Lock for QA Tablet' }).click();
  await expect(page.getByRole('button', { name: 'Disable Device Lock for QA Tablet' })).toBeVisible();
  await page.getByRole('button', { name: 'Disable Device Lock for QA Tablet' }).click();
  await expect(page.getByRole('button', { name: 'Enable Device Lock for QA Tablet' })).toBeVisible();
  await page.getByRole('button', { name: 'Revoke QA Tablet' }).click();
  const confirmation = page.getByRole('dialog', { name: 'Revoke QA Tablet?' });
  await expect(confirmation).toBeVisible();
  const revocation = page.waitForResponse((response) => response.url().endsWith('/revoke'), { timeout: 30_000 });
  await confirmation.getByRole('button', { name: 'Revoke immediately' }).click();
  expect((await revocation).status()).toBe(200);
  await expect(page.getByText('Android · Revoked — HTTP 403 enforced')).toBeVisible();
  const overview = await page.request.get(`${api}/account/overview`);
  expect((await overview.json()).devices).toEqual(expect.arrayContaining([
    expect.objectContaining({ id: device.id, status: 'revoked' }),
  ]));
});

test('F09 email confirmation permanently deletes the account and signs out', async ({ page }) => {
  const email = await signup(page);
  await registerPair(page);
  await page.goto('/account');
  await page.getByRole('button', { name: 'Permanently Delete Account' }).click();
  const dialog = page.getByRole('dialog');
  const confirm = dialog.getByRole('button', { name: 'Delete everything permanently' });
  await expect(confirm).toBeDisabled();
  await dialog.getByRole('textbox').fill('different@example.test');
  await expect(confirm).toBeDisabled();
  await dialog.getByRole('textbox').fill(email);
  await expect(confirm).toBeEnabled();
  await checkLayoutAndAxe(page);
  const deletion = page.waitForResponse((res) => res.url().endsWith('/account/delete'));
  await confirm.click();
  expect((await deletion).status()).toBe(200);
  await expect(page).toHaveURL(/\?deleted=1$/);
  expect((await page.context().cookies()).some((cookie) => cookie.name === 'tetherpane_session')).toBe(false);
  expect((await page.request.get(`${api}/account/overview`)).status()).toBe(401);
  const signin = await page.request.post(`${api}/auth/session`, { data: { mode: 'signin', email, password } });
  expect(signin.status()).toBe(401);
  const replacement = await page.request.post(`${api}/auth/session`, { data: { mode: 'signup', email, password } });
  expect(replacement.status()).toBe(201);
  const overview = await page.request.get(`${api}/account/overview`);
  expect(overview.status()).toBe(200);
  expect(await overview.json()).toMatchObject({ hosts: [], devices: [] });
});

test('stream preview reports latency, toggles 4:4:4, and dispatches mixed-locale IME text', async ({ page }) => {
  await page.goto('/preview-stream');
  await page.getByRole('button', { name: 'Local E2EE Loopback' }).click();
  const hud = page.getByLabel('Stream performance');
  await expect(hud).toContainText(/\d+ ms local/);
  await expect(hud).toContainText(/\d+ FPS/);
  const sharp = page.getByRole('button', { name: 'Text-Sharp 4:4:4' });
  await expect(sharp).toHaveAttribute('aria-pressed', 'false');
  await sharp.click();
  await expect(sharp).toHaveAttribute('aria-pressed', 'true');
  await expect(hud).toContainText('4:4:4');
  const input = page.getByLabel('UTF-8 / IME text input');
  await input.fill(text);
  await input.dispatchEvent('compositionstart', { data: text });
  await page.getByRole('form', { name: 'UTF-8 text input' }).evaluate((form: HTMLFormElement) => {
    form.requestSubmit();
  });
  const received = page.locator('output[for="stream-ime"]');
  await expect(received).toHaveCount(0);
  await input.dispatchEvent('compositionend', { data: text });
  await page.getByRole('button', { name: 'Send text' }).click();
  await expect(received).toHaveText(text);
  await expect(page.getByText(/Loopback RX input #\d+: text/)).toBeVisible();
  await checkLayoutAndAxe(page);
});
