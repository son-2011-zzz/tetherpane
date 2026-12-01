'use strict';

// Captures the five Vietnamese v2 showcase screenshots from a real TetherPane UI server.
// Usage: node tests/e2e/capture_v2_showcase.js --exe <TetherPane.exe> --out-dir <dir>

const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { existsSync } = require('node:fs');
const { mkdir, mkdtemp, rm } = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const {
  DESKTOP, DISCOVERY_TIMEOUT, REPO_ROOT, TIMEOUT,
  loadPlaywright, waitForServer, waitForExit, monitorPage, ideTargets,
  openPage, openAcp, openNode, setLanguage, setTheme, hudMetrics, openLabTab, arenaContestants,
  pickArenaPair, runArenaUi,
} = require('./regression_suite.js');

const SHOTS = {
  acp: 'v2_showcase_acp_obsidian_vi.png',
  hud: 'v2_showcase_hud_cmdk_vi.png',
  arena: 'v2_showcase_arena_live_vi.png',
  radar: 'v2_showcase_git_radar_vi.png',
  light: 'v2_showcase_light_quartz_vi.png',
};

function parseArgs(args) {
  const options = {};
  for (let i = 0; i < args.length; i++) {
    const value = args[i + 1];
    switch (args[i]) {
      case '--exe':
      case '--out-dir':
        assert(value && !value.startsWith('--'), `${args[i]} requires a path`);
        options[args[i] === '--exe' ? 'exe' : 'outDir'] = path.resolve(value);
        i++;
        break;
      default:
        throw new Error(`Unknown argument: ${args[i]}`);
    }
  }
  assert(options.exe && options.outDir, 'Usage: capture_v2_showcase.js --exe <path> --out-dir <dir>');
  assert(existsSync(options.exe), `TetherPane executable not found at ${options.exe}`);
  return options;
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

async function captureArena(page, outDir) {
  await openLabTab(page, 'arena', 'arena.list', 'tp-arena-history-refresh');
  const picks = pickArenaPair(await arenaContestants(page));
  assert.equal(picks.length, 2, 'The arena showcase needs two installed, reachable CLI models');
  // The first contestant also judges, so the grid shows a real Winner badge.
  const result = await runArenaUi(page, picks, { judge: picks[0] });
  for (const item of result.results) {
    assert(item.ok && /\b42\b/.test(item.output) && item.tokens > 0 && item.duration_ms > 0,
      `${item.agent}/${item.model} did not return a measured 42: ${item.error ?? item.output}`);
  }
  await page.locator('#tp-arena-grid').scrollIntoViewIfNeeded();
  return shoot(page, outDir, SHOTS.arena, {
    contestants: result.results.map(item => `${item.agent}/${item.model}`),
    winner: result.winner_model ?? null,
    ...(result.winner_model ? {} : { warning: 'The judge did not pick a winner, so no Winner badge is shown' }),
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

async function main() {
  const { exe, outDir } = parseArgs(process.argv.slice(2));
  await mkdir(outDir, { recursive: true });
  const { chromium } = loadPlaywright();
  const temp = await mkdtemp(path.join(os.tmpdir(), 'tetherpane-showcase-'));
  const descriptor = path.join(temp, 'server.json');
  // The repository is the workspace so Git Radar shows its real branch and history; data stays in a temp root.
  const child = spawn(exe, ['--ui-server', descriptor, '--data-root', path.join(temp, 'data')], {
    cwd: REPO_ROOT, windowsHide: true, stdio: 'ignore',
    env: { ...process.env, OPENAI_API_KEY: '', ANTHROPIC_API_KEY: '', GEMINI_API_KEY: '', GOOGLE_API_KEY: '' },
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
    const context = await browser.newContext({ viewport: DESKTOP, locale: 'vi-VN' });
    const page = await context.newPage();
    page.setDefaultTimeout(TIMEOUT);
    const monitor = monitorPage(page);
    const response = await monitor.race(page.goto(server.url, { waitUntil: 'domcontentloaded', timeout: 30_000 }));
    assert(response?.ok(), `UI server returned HTTP ${response?.status()}`);
    await monitor.race(page.locator('#connect #ide-list .ide-pill').first()
      .waitFor({ state: 'visible', timeout: DISCOVERY_TIMEOUT }));
    await monitor.race(setLanguage(page, 'vi'));
    const steps = { acp: captureAcp, hud: captureHud, arena: captureArena, radar: captureRadar, light: captureLight };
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
