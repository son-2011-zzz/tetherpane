'use strict';

// Captures six Vietnamese v2 showcase screenshots from a real TetherPane UI server.
// Usage: node tests/e2e/capture_v2_showcase.js --exe <TetherPane.exe> --out-dir <dir>

const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { existsSync } = require('node:fs');
const { mkdir, mkdtemp, rm } = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const {
  DESKTOP, MOBILE, DISCOVERY_TIMEOUT, REPO_ROOT, TIMEOUT,
  loadPlaywright, uiServerEnv, waitForServer, waitForExit, monitorPage, ideTargets,
  openPage, openAcp, openNode, setLanguage, setTheme, hudMetrics, topbarOverflow, openLabTab, arenaContestants,
  pickArenaPair, runArenaUi,
} = require('./regression_suite.js');

const SHOTS = {
  acp: 'v2_showcase_acp_obsidian_vi.png',
  hud: 'v2_showcase_hud_cmdk_vi.png',
  arena: 'v2_showcase_arena_live_vi.png',
  arenaSmoke: 'v2_showcase_arena_smoke_vi.png',
  radar: 'v2_showcase_git_radar_vi.png',
  light: 'v2_showcase_light_quartz_vi.png',
  mobile: 'v2_showcase_mobile_390x844_vi.png',
};

function parseArgs(args) {
  const options = {};
  let liveCli;
  for (let i = 0; i < args.length; i++) {
    const value = args[i + 1];
    switch (args[i]) {
      case '--exe':
      case '--out-dir':
        assert(value && !value.startsWith('--'), `${args[i]} requires a path`);
        options[args[i] === '--exe' ? 'exe' : 'outDir'] = path.resolve(value);
        i++;
        break;
      case '--live-cli':
        assert(liveCli !== false, '--live-cli cannot be combined with --quick or --skip-live-cli');
        liveCli = true;
        break;
      case '--quick':
      case '--skip-live-cli':
        assert(liveCli !== true, `${args[i]} cannot be combined with --live-cli`);
        liveCli = false;
        break;
      default:
        throw new Error(`Unknown argument: ${args[i]}`);
    }
  }
  assert(options.exe && options.outDir, 'Usage: capture_v2_showcase.js --exe <path> --out-dir <dir>');
  assert(existsSync(options.exe), `TetherPane executable not found at ${options.exe}`);
  return { ...options, liveCli: liveCli ?? true };
}

async function shoot(page, outDir, name, details = {}) {
  const file = path.join(outDir, name);
  await page.evaluate(() => document.fonts.ready);
  await new Promise(resolve => setTimeout(resolve, 500));
  await page.screenshot({ path: file, animations: 'disabled', caret: 'hide' });
  return { file, ...details };
}

async function captureAcp(page, outDir) {
  await setTheme(page, 'dark');
  await openAcp(page);
  const hud = await hudMetrics(page);
  await openNode(page, Math.min(1, await page.locator('#nodes .graph-node').count() - 1));
  return shoot(page, outDir, SHOTS.acp, { hud: hud.texts });
}

async function captureHud(page, outDir) {
  await page.locator('#popover-close').click();
  await page.locator('#tp-hud-pill').click();
  await page.locator('#tp-hud-drawer .tp-row').waitFor({ state: 'visible' });
  await page.evaluate(() => document.activeElement?.blur());
  await page.keyboard.press('Control+k');
  await page.locator('#tp-cmdk-dialog').waitFor({ state: 'visible' });
  await page.locator('#tp-cmdk-input').fill('Git');
  await page.locator('#tp-cmdk-list .tp-cmdk-item').first().waitFor({ state: 'visible' });
  const shot = await shoot(page, outDir, SHOTS.hud);
  await page.keyboard.press('Escape');
  await page.locator('#tp-cmdk-dialog').waitFor({ state: 'hidden' });
  if (await page.locator('#tp-hud-drawer').isVisible()) await page.keyboard.press('Escape');
  await page.locator('#tp-hud-drawer').waitFor({ state: 'hidden' });
  return shot;
}

async function captureArena(page, outDir, liveCli) {
  await openLabTab(page, 'arena', 'arena.list', 'tp-arena-history-refresh');
  const contestants = await arenaContestants(page);
  if (!liveCli) return shoot(page, outDir, SHOTS.arenaSmoke, { live: false, contestants: contestants.length });
  const picks = pickArenaPair(contestants, await ideTargets(page));
  assert.equal(picks.length, 2, 'The arena showcase needs two installed, reachable CLI models');
  // The first contestant also judges the real replies.
  const result = await runArenaUi(page, picks, { judge: picks[0] });
  assert.equal(result.results?.length, picks.length, 'Arena must return both contestants');
  for (const item of result.results) {
    assert(item.ok && item.output.trim() === '42' && item.tokens > 0 && item.duration_ms > 0 && item.tokens_per_sec > 0,
      `${item.agent}/${item.model} did not return a measured 42: ${item.error ?? item.output}`);
  }
  for (const output of await page.locator('#tp-arena-grid article.tp-lab-racer pre.tp-lab-out').allTextContents()) {
    assert.equal(output.trim(), '42', 'Arena cards must render the live reply');
  }
  const winningCard = page.locator('#tp-arena-grid article.is-winner');
  const badge = winningCard.locator('.tp-lab-badge.win');
  assert.equal(await winningCard.count(), 1, 'Exactly one contestant must win the run');
  assert((await winningCard.locator('strong').innerText()).includes(result.winner_model), 'Winner must match the backend');
  assert.equal((await badge.textContent()).trim(), '🏆 Chiến thắng', 'Winner badge must be localized');
  const winnerBadgeVisible = await badge.isVisible();
  assert(winnerBadgeVisible, 'Winner badge must be visible');
  let warning;
  if (!result.judge?.winner_model) warning = 'The judge did not pick a winner';
  await badge.scrollIntoViewIfNeeded();
  return shoot(page, outDir, SHOTS.arena, {
    contestants: result.results.map(item => `${item.agent}/${item.model}`),
    winner: result.winner_model ?? null,
    winnerBadgeVisible,
    warning,
  });
}
async function captureRadar(page, outDir) {
  const radar = await openLabTab(page, 'radar', 'git.radar', 'tp-radar-refresh');
  assert.equal(radar?.is_git_repo, true, 'The Git Radar showcase needs the repository as its workspace');
  await page.waitForFunction(branch => document.querySelector('#tp-radar-hud')?.innerText.includes(branch),
    radar.branch, { timeout: TIMEOUT });
  await page.locator('#tp-tabbtn-radar').scrollIntoViewIfNeeded();
  return shoot(page, outDir, SHOTS.radar, { branch: radar.branch, commits: radar.recent_commits?.length });
}

async function captureLight(page, outDir) {
  await setTheme(page, 'light');
  await openPage(page, 'connect');
  const installed = (await ideTargets(page)).filter(target => target.installed).map(target => target.id);
  await page.locator('#connect #ide-list .ide-pill').first().waitFor({ state: 'visible' });
  const hud = await hudMetrics(page);
  return shoot(page, outDir, SHOTS.light, { installedIdes: installed, hud: hud.texts });
}

async function captureMobile(page, outDir) {
  await setTheme(page, 'dark');
  await openPage(page, 'lab');
  await page.locator('#tp-tab-arena').waitFor({ state: 'visible' });
  await page.locator('#tp-hud-pill').waitFor({ state: 'visible' });
  const viewport = await page.evaluate(() => ({
    width: document.documentElement.clientWidth,
    height: document.documentElement.clientHeight,
    language: document.documentElement.lang,
  }));
  assert.deepEqual(viewport, { ...MOBILE, language: 'vi' }, 'Mobile showcase viewport and language');
  const layout = await topbarOverflow(page);
  const lab = await page.locator('#lab').evaluate(element => {
    const { left, right } = element.getBoundingClientRect();
    const clippedControls = [...element.querySelectorAll('button, textarea, select, input')].filter(control => {
      const bounds = control.getBoundingClientRect();
      return bounds.width > 0 && (bounds.left < left || bounds.right > right);
    }).map(control => control.id || control.textContent.trim() || control.tagName);
    return { overflow: element.scrollWidth - element.clientWidth, clippedControls };
  });
  assert(layout.pillVisible && layout.bar === 0 && layout.page === 0 && !layout.offenders.length &&
    lab.overflow === 0 && !lab.clippedControls.length,
    `Mobile layout overflows horizontally: ${JSON.stringify({ ...layout, lab })}`);
  return shoot(page, outDir, SHOTS.mobile, { ...viewport, horizontalOverflow: 0, browserErrors: 0 });
}

async function navigateShowcase(page, url, monitor) {
  page.setDefaultTimeout(TIMEOUT);
  const response = await monitor.race(page.goto(url, { waitUntil: 'domcontentloaded', timeout: 30_000 }));
  assert(response?.ok(), `UI server returned HTTP ${response?.status()}`);
  await monitor.race(page.locator('#connect #ide-list .ide-pill').first()
    .waitFor({ state: 'visible', timeout: DISCOVERY_TIMEOUT }));
  if (!await page.locator('html[lang="vi"]').count()) await monitor.race(setLanguage(page, 'vi'));
}

async function main() {
  const { exe, outDir, liveCli } = parseArgs(process.argv.slice(2));
  await mkdir(outDir, { recursive: true });
  const { chromium } = loadPlaywright();
  const temp = await mkdtemp(path.join(os.tmpdir(), 'tetherpane-showcase-'));
  const descriptor = path.join(temp, 'server.json');
  // The repository is the workspace so Git Radar shows its real branch and history; data stays in a temp root.
  const child = spawn(exe, ['--ui-server', descriptor, '--data-root', path.join(temp, 'data')], {
    cwd: REPO_ROOT, windowsHide: true, stdio: 'ignore',
    env: uiServerEnv(),
  });
  const exited = new Promise(resolve => {
    let error;
    child.once('error', cause => { error = cause; });
    child.once('close', (code, signal) => resolve({ code, signal, error }));
  });
  let server;
  let browser;
  const report = summary => console.log(JSON.stringify(summary));
  const redact = message => (server?.token ? message.replaceAll(server.token, '[redacted]') : message);
  try {
    server = await waitForServer(descriptor, exited);
    browser = await chromium.launch({ headless: true });
    const mobileContext = await browser.newContext({
      viewport: MOBILE, locale: 'vi-VN', isMobile: true, hasTouch: true, deviceScaleFactor: 1,
    });
    const mobilePage = await mobileContext.newPage();
    const mobileMonitor = monitorPage(mobilePage);
    await navigateShowcase(mobilePage, server.url, mobileMonitor);
    const mobileShot = await mobileMonitor.race(captureMobile(mobilePage, outDir));
    if (mobileMonitor.failure) throw mobileMonitor.failure;
    await mobileContext.close();
    report({ shot: SHOTS.mobile, status: 'captured', ...mobileShot });

    const context = await browser.newContext({ viewport: DESKTOP, locale: 'vi-VN', deviceScaleFactor: 1 });
    const page = await context.newPage();
    const monitor = monitorPage(page);
    await navigateShowcase(page, server.url, monitor);
    const steps = {
      acp: captureAcp,
      hud: captureHud,
      [liveCli ? 'arena' : 'arenaSmoke']: (p, dir) => captureArena(p, dir, liveCli),
      radar: captureRadar,
      light: captureLight,
    };
    for (const [name, step] of Object.entries(steps)) {
      const details = await monitor.race(step(page, outDir));
      if (monitor.failure) throw monitor.failure;
      report({ shot: SHOTS[name], status: 'captured', ...details });
    }
  } catch (error) {
    report({ phase: 'showcase', status: 'failed', error: redact(error.message) });
    process.exitCode = 1;
  } finally {
    await shutdown({ browser, server, child, exited, report, redact });
    await rm(temp, { recursive: true, force: true, maxRetries: 3 });
  }
}
// Stops only the server this script spawned: POST /__shutdown, then the child PID as a last resort.
async function shutdown({ browser, server, child, exited, report, redact }) {
  try {
    if (browser) await browser.close();
    if (server) {
      const response = await fetch(server.shutdown_url, {
        method: 'POST', headers: { 'x-ui-token': server.token }, signal: AbortSignal.timeout(TIMEOUT),
      });
      assert.equal(response.status, 200, 'UI server shutdown HTTP status');
      const { code, error } = await waitForExit(exited);
      if (error) throw error;
      assert.equal(code, 0, 'TetherPane exit code after shutdown');
      report({ phase: 'shutdown', status: 'passed', exitCode: code });
    }
  } catch (error) {
    report({ phase: 'shutdown', status: 'failed', error: redact(error.message) });
    process.exitCode = 1;
  } finally {
    if (child.pid && child.exitCode === null && child.signalCode === null) {
      child.kill();
      await waitForExit(exited);
    }
  }
}

main().catch(error => {
  console.error(JSON.stringify({ phase: 'harness', status: 'failed', error: error.message }));
  process.exitCode = 1;
});
