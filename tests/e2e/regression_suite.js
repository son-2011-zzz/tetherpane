'use strict';

const assert = require('node:assert/strict');
const { execFileSync, spawn } = require('node:child_process');
const { existsSync, readFileSync, realpathSync, statSync, writeFileSync } = require('node:fs');
const { mkdir, mkdtemp, rm } = require('node:fs/promises');
const http = require('node:http');
const { once } = require('node:events');
const os = require('node:os');
const path = require('node:path');
const { setTimeout: delay } = require('node:timers/promises');

const TIMEOUT = 20_000;
const DISCOVERY_TIMEOUT = 75_000;
const RUN_TIMEOUT = 220_000;
const DESKTOP = { width: 1280, height: 840 };
const MOBILE = { width: 390, height: 844 };
const LANGUAGES = ['en', 'vi', 'fr', 'de', 'ja', 'ko', 'zh'];
const FAKE_MODELS = new Set(['qwen3-vl-2b', 'gui-owl-4b', 'gpt-5.4', 'claude-opus-4-6']);
const isFakeModel = id => FAKE_MODELS.has(id.toLowerCase()) || /^(?:qwen3|gui-owl)/i.test(id);
const CLI_PREFERENCES = [
  ['agy_cli', 'gemini-4-neon-low'],
  ['agy_cli', 'gemini-4-neon-medium'],
  ['codex', 'gpt-6.2-sol'],
];
const CLI_GROUP_LABELS = {
  agy_cli: 'Antigravity',
  codex: 'Codex CLI',
  claude_code: 'Claude Code',
};
const REPO_ROOT = path.resolve(__dirname, '../..');
const VIEWPORTS = [DESKTOP, { width: 980, height: 660 }, { width: 640, height: 700 }];
const THEMES = { dark: 'Obsidian Aurora', light: 'Quartz Daylight' };
const ARENA_PROMPT = 'Reply with only 42';
const ARENA_PREFERENCES = [
  ['agy_cli', 'gemini-4-neon-low'],
  ['codex', 'gpt-6.2-sol'],
  ['agy_cli', 'gemini-4-neon-medium'],
];
const RADAR_BRANCH = 'reg-11-radar';
const canonicalAgent = agent => ({ antigravity: 'agy_cli', claude: 'claude_code' })[agent] ?? agent;

// Check executables and launchers independently of the application's config files.
const IDE_BINARIES = {
  antigravity: ['antigravity', 'AppData/Local/Programs/antigravity/Antigravity.exe'],
  agy_cli: ['agy', 'AppData/Local/agy/bin/agy.exe'],
  claude_code: ['claude', '.local/bin/claude.exe'],
  codex: ['codex', 'AppData/Local/Programs/OpenAI/Codex/bin/codex.exe'],
  cursor: ['cursor', 'AppData/Local/Programs/cursor/Cursor.exe'],
  windsurf: ['windsurf', 'AppData/Local/Programs/Windsurf/Windsurf.exe'],
  gemini_cli: ['gemini'],
  opencode: ['opencode'],
  goose_cli: ['goose'],
  auggie_cli: ['auggie'],
};

function parseArgs(args) {
  const options = { skipLiveCli: false, keepArtifacts: false, artifactsDir: null };
  for (let i = 0; i < args.length; i++) {
    switch (args[i]) {
      case '--skip-live-cli':
        options.skipLiveCli = true;
        break;
      case '--keep-artifacts':
        options.keepArtifacts = true;
        break;
      case '--artifacts-dir':
        assert(args[i + 1] && !args[i + 1].startsWith('--'), '--artifacts-dir requires a directory');
        options.artifactsDir = path.resolve(args[++i]);
        options.keepArtifacts = true;
        break;
      case '--port': {
        const port = args[++i];
        assert(/^\d+$/.test(port ?? '') && +port > 0 && +port <= 65535, '--port requires a number from 1 to 65535');
        options.port = Number(port);
        break;
      }
      case '--url':
        assert(args[i + 1] && !args[i + 1].startsWith('--'), '--url requires a server URL');
        options.url = new URL(args[++i]);
        assert(options.url.protocol === 'http:' && options.url.hostname === '127.0.0.1' &&
          !options.url.username && !options.url.password, '--url requires an HTTP URL on 127.0.0.1');
        break;
      default:
        throw new Error(`Unknown argument: ${args[i]}`);
    }
  }
  assert(!(options.port && options.url), '--port and --url are mutually exclusive');
  return options;
}

// Older EXEs bind an ephemeral port. Expose that private test server on the
// requested loopback port, preserving its token and same-origin checks.
function forwardServer(upstream, port) {
  const { host, origin } = new URL(`http://127.0.0.1:${port}`);
  return http.createServer((request, response) => {
    const headers = { ...request.headers };
    if (headers.host !== host ||
        (headers.origin && headers.origin !== origin) || request.url.startsWith('/__shutdown')) {
      response.writeHead(403).end();
      return;
    }
    headers.host = upstream.host;
    if (headers.origin) headers.origin = upstream.origin;
    const forwarded = http.request(upstream.origin, { method: request.method, path: request.url, headers }, reply => {
      response.writeHead(reply.statusCode, reply.headers);
      reply.pipe(response);
    });
    forwarded.on('error', () => { if (!response.headersSent) response.writeHead(502); response.end(); });
    response.on('close', () => { if (!response.writableEnded) forwarded.destroy(); });
    request.pipe(forwarded);
  });
}

function loadPlaywright() {
  if (process.env.PLAYWRIGHT_PATH) return require(process.env.PLAYWRIGHT_PATH);
  try {
    return require('playwright');
  } catch (error) {
    if (error.code !== 'MODULE_NOT_FOUND' || !error.message.startsWith("Cannot find module 'playwright'")) throw error;
  }
  const fallback = 'C:/Users/saoma/Desktop/groknew/node_modules/playwright';
  assert(existsSync(fallback), 'Playwright is missing. Install it or set PLAYWRIGHT_PATH to its package directory.');
  return require(fallback);
}

function uiServerEnv() {
  return {
    ...process.env,
    OPENAI_API_KEY: '', ANTHROPIC_API_KEY: '', GEMINI_API_KEY: '', GOOGLE_API_KEY: '',
    TETHERPANE_BIND: '127.0.0.1:0', TETHERPANE_DISCOVERY_ADDR: '127.0.0.1:0',
    TETHERPANE_RELAY_URL: '', TETHERPANE_RELAY_TICKET: '',
  };
}

async function waitForServer(descriptor, exited) {
  const deadline = Date.now() + 30_000;
  while (Date.now() < deadline) {
    if (existsSync(descriptor)) {
      try {
        const server = JSON.parse(readFileSync(descriptor, 'utf8'));
        if (server.url && server.shutdown_url && server.token) return server;
      } catch (error) {
        // The descriptor may be visible while the child is still writing it.
        if (!(error instanceof SyntaxError)) throw error;
      }
    }
    const exit = await Promise.race([delay(100), exited]);
    if (exit) {
      throw exit.error || new Error(`TetherPane exited before startup (code ${exit.code}, signal ${exit.signal})`);
    }
  }
  throw new Error('Timed out waiting for a complete TetherPane UI server descriptor');
}

async function waitForExit(exited) {
  const timer = new AbortController();
  try {
    return await Promise.race([
      exited,
      delay(TIMEOUT, null, { signal: timer.signal }).then(() => {
        throw new Error('Timed out waiting for TetherPane to exit');
      }),
    ]);
  } finally {
    timer.abort();
  }
}

function monitorPage(page) {
  let resolveFailure;
  let failure;
  const failed = new Promise(resolve => { resolveFailure = resolve; });
  const fail = message => {
    if (failure) return;
    failure = new Error(message);
    resolveFailure(failure);
  };
  page.on('dialog', dialog => {
    fail(`Unexpected native browser dialog (${dialog.type()}): ${dialog.message()}`);
    void dialog.dismiss().catch(() => {});
  });
  page.on('console', message => {
    if (message.type() === 'error') fail(`Browser console error: ${message.text()}`);
  });
  page.on('pageerror', error => fail(`Uncaught page error: ${error.message}`));
  page.on('response', response => {
    if (response.status() >= 500) {
      fail(`HTTP ${response.status()} ${response.request().method()} ${new URL(response.url()).pathname}`);
    }
  });
  return {
    get failure() { return failure; },
    race: operation => Promise.race([operation, failed.then(error => { throw error; })]),
  };
}

function ipcResult(reply) {
  const data = typeof reply === 'string' ? JSON.parse(reply) : reply;
  assert.equal(data?.ok, true, data?.error || 'Invalid IPC reply');
  return data.result;
}

async function ipc(page, method, params = {}) {
  const id = `reg-${method}`;
  const { status, envelope } = await page.evaluate(async request => {
    const response = await fetch('/__ipc', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(request),
    });
    return { status: response.status, envelope: response.ok ? await response.json() : null };
  }, { id, method, params });
  assert.equal(status, 200, `${method} HTTP status`);
  assert.equal(envelope.id, id, `${method} IPC response ID`);
  return ipcResult(envelope.reply);
}

function waitForIpc(page, method, timeout = TIMEOUT) {
  return page.waitForResponse(response => {
    const request = response.request();
    return new URL(response.url()).pathname === '/__ipc' &&
      request.method() === 'POST' && request.postDataJSON()?.method === method;
  }, { timeout }).then(async response => {
    assert.equal(response.status(), 200, `${method} HTTP status`);
    return ipcResult((await response.json()).reply);
  }).catch(error => {
    throw new Error(`${method}: ${error.message}`, { cause: error });
  });
}

async function ideTargets(page) {
  const scan = await ipc(page, 'ide.scan');
  const targets = scan?.targets ?? scan?.ides;
  assert(Array.isArray(targets) && targets.length > 0, 'ide.scan did not return any targets');
  return targets;
}

async function catalogModels(page) {
  const catalog = await ipc(page, 'model.catalog');
  assert(Array.isArray(catalog) || Array.isArray(catalog?.models) || Array.isArray(catalog?.catalog) ||
    (catalog?.groups && typeof catalog.groups === 'object'), 'Invalid model.catalog result');
  const models = Array.isArray(catalog) ? [...catalog] : [...(catalog?.models ?? catalog?.catalog ?? [])];
  for (const [name, group] of Object.entries(catalog?.groups ?? {})) {
    const items = Array.isArray(group) ? group : group?.models;
    assert(Array.isArray(items), `Invalid model catalog group: ${name}`);
    for (const model of items) {
      models.push({ provider: name, ...model, group: name });
    }
  }
  return models;
}

function fileExists(file) {
  return typeof file === 'string' && statSync(file, { throwIfNoEntry: false })?.isFile();
}

function hasBinary(target, cwd) {
  const known = IDE_BINARIES[target.id];
  const reported = [target.binary_path, target.executable_path, target.executable];
  if (reported.some(file => typeof file === 'string' && path.isAbsolute(file) &&
      /\.(exe|com|cmd|bat)$/i.test(file) && fileExists(file))) return true;
  if (!known) return false;
  const [command, ...candidates] = known;
  if (candidates.some(relative => fileExists(path.join(os.homedir(), relative)))) return true;
  const { LOCALAPPDATA, APPDATA, PROGRAMFILES } = process.env;
  const installRoots = [
    path.join(os.homedir(), 'bin'),
    path.join(os.homedir(), '.local', 'bin'),
    ...(APPDATA ? [path.join(APPDATA, 'npm')] : []),
    ...(LOCALAPPDATA ? [path.join(LOCALAPPDATA, 'Microsoft/WinGet/Links')] : []),
  ];
  const programRoots = [
    PROGRAMFILES, process.env['PROGRAMFILES(X86)'], LOCALAPPDATA,
    LOCALAPPDATA && path.join(LOCALAPPDATA, 'Programs'),
  ].filter(Boolean);
  for (const root of programRoots) {
    installRoots.push(path.join(root, command), path.join(root, command, 'bin'));
  }
  if (installRoots.some(root => ['.exe', '.cmd', '.bat'].some(ext => fileExists(path.join(root, command + ext))))) {
    return true;
  }
  try {
    const results = execFileSync(path.join(process.env.SystemRoot || 'C:/Windows', 'System32', 'where.exe'),
      [command], { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], timeout: TIMEOUT });
    if (results.split(/\r?\n/).some(file => fileExists(file.trim()))) return true;
  } catch (error) {
    if (error.status !== 1) throw error;
  }
  if (!target.running) return false;
  const processes = execFileSync(path.join(process.env.SystemRoot || 'C:/Windows', 'System32', 'tasklist.exe'),
    ['/fi', `imagename eq ${command}.exe`, '/fo', 'csv', '/nh'],
    { encoding: 'utf8', windowsHide: true, timeout: TIMEOUT });
  return processes.toLowerCase().includes(`"${command}.exe",`);
}

const nav = (page, name) => page.locator(`aside.rail nav button[data-page="${name}"]`);
const nodes = page => page.locator('#nodes .graph-node');
const dock = page => page.locator('#dock-model');
const popover = page => page.locator('#node-popover');
const optionValues = select => select.locator('option').evaluateAll(options => options.map(option => option.value));

async function openPage(page, name) {
  await nav(page, name).click();
  await page.locator(`#${name}`).waitFor({ state: 'visible' });
}

async function openAcp(page) {
  await Promise.all([
    waitForIpc(page, 'workflow.list'),
    waitForIpc(page, 'model.catalog', DISCOVERY_TIMEOUT),
    waitForIpc(page, 'ide.scan'),
    openPage(page, 'acp'),
  ]);
  await page.waitForFunction(() =>
    document.querySelector('#workflows').options.length > 0 &&
    document.querySelector('#dock-model').options.length > 0, null, { timeout: TIMEOUT });
}

async function setLanguage(page, language) {
  await page.locator('#language-menu').click();
  const item = page.locator('#languages button').filter({ hasText: new RegExp(`^${language.toUpperCase()}\\b`) });
  const committed = waitForIpc(page, 'prefs.set');
  await Promise.all([committed, item.click()]);
  // The menu is also updated by applyLanguage, so this waits for the rendered language.
  const languages = page.locator('html[lang="' + language + '"]');
  await languages.waitFor({ state: 'attached' });
  assert.equal(await page.locator('#languages').isVisible(), false, 'Language menu should close after selection');
}

function modelsForAgent(models, target) {
  const canonical = agent => ({ antigravity: 'agy_cli', claude: 'claude_code' })[agent] ?? agent;
  return models.filter(model => canonical(model.agent) === target.id ||
    (!model.agent && [model.provider, model.group].some(owner => canonical(owner) === target.id)));
}

async function openNode(page, index) {
  await nodes(page).nth(index).locator('.node-model').click();
  await popover(page).waitFor({ state: 'visible' });
}

async function openStepOptions(page) {
  const details = page.locator('#node-more-options');
  if (!await details.evaluate(element => element.open)) await details.locator('summary').click();
}

async function deleteSelectedNode(page, expectedCount) {
  await openStepOptions(page);
  await page.locator('#inspector-delete').click();
  const confirm = page.locator('#confirm-dialog');
  await confirm.waitFor({ state: 'visible' });
  await confirm.locator('button[type="submit"]').click();
  await confirm.waitFor({ state: 'hidden' });
  await page.waitForFunction(count => document.querySelectorAll('#nodes .graph-node').length === count,
    expectedCount);
}

async function runWorkflow(page, task) {
  const submit = page.locator('#workflow-form button[type="submit"]');
  await page.locator('#workflow-task').fill(task);
  const [run] = await Promise.all([
    waitForIpc(page, 'workflow.run', RUN_TIMEOUT),
    submit.click(),
  ]);
  await page.waitForFunction(() => !document.querySelector('#workflow-form button[type="submit"]').disabled);
  assert.equal(run.status, 'completed', 'Workflow should complete');
  return run;
}

async function reg_01_strict_installed_ides_only({ page, cwd }) {
  await page.locator('#connect').waitFor({ state: 'visible' });
  const targets = await ideTargets(page);
  const pills = page.locator('#connect #ide-list .ide-pill');
  await pills.first().waitFor({ state: 'visible' });
  const labels = await pills.allTextContents();
  for (const target of targets) {
    assert.equal(typeof target.installed, 'boolean', `${target.id} must report installation status`);
    assert(!target.linked || target.installed, `${target.id} is linked without an installed binary`);
    const installed = hasBinary(target, cwd);
    assert(!target.installed || installed, `${target.id} reports installed but has no executable or launcher`);
    const label = labels.find(text => text.startsWith(`${target.name} ·`));
    assert(label, `Connect is missing the IDE pill for ${target.id}`);
    if (!installed) {
      assert(!/·\s*(Connected|Đã kết nối)\s*$/iu.test(label), `${target.id} shows ${label} without a binary`);
    }
  }
  return { targets: targets.length, installed: targets.filter(target => target.installed).length };
}

async function reg_02_zero_hardcoded_fake_models_and_no_fake_vision_buttons({ page }) {
  await openPage(page, 'assistant');
  assert.equal(await page.locator('#vision-model').count(), 0, 'Assistant must not render vision model buttons');
  const hardware = page.locator('#hardware');
  await hardware.waitFor({ state: 'visible' });
  await page.waitForFunction(
    () => /\bOCR\b/i.test(document.querySelector('#hardware').innerText),
    null, { timeout: TIMEOUT },
  );

  const models = await catalogModels(page);
  const nonEmpty = value => typeof value === 'string' && value.trim().length > 0;
  for (const model of models) {
    assert(nonEmpty(model?.id), 'Every catalog model needs a non-empty ID');
    assert(nonEmpty(model.agent) || nonEmpty(model.provider), `${model.id} must have an agent or provider`);
    assert(!isFakeModel(model.id), `Fake model in catalog: ${model.id}`);
  }
  await openAcp(page);
  const options = await optionValues(dock(page));
  assert(options.includes('auto'), 'ACP model options did not load');
  for (const model of options) {
    assert(!isFakeModel(model), `Fake model in ACP dock: ${model}`);
  }
  return { catalogModels: models.length, dockOptions: options.length };
}

async function reg_03_acp_persistent_rail_and_single_row_toolbar({ page }) {
  for (const viewport of VIEWPORTS) {
    await page.setViewportSize(viewport);
    await openAcp(page);
    const rail = page.locator('aside.rail');
    assert(await rail.isVisible(), `ACP rail hidden at ${viewport.width}×${viewport.height}`);
    assert.notEqual(await rail.evaluate(el => getComputedStyle(el).display), 'none');
    for (const name of ['connect', 'chat', 'acp', 'lab', 'assistant', 'appearance']) {
      assert(await nav(page, name).isVisible(), `ACP nav button ${name} hidden at ${viewport.width}px`);
    }
    const layout = await topbarOverflow(page);
    assert(layout.pillVisible && layout.bar <= 1 && layout.page <= 1 && !layout.offenders.length,
      `ACP topbar overflow at ${viewport.width}px: ${JSON.stringify(layout)}`);
  }

  await page.setViewportSize(DESKTOP);
  await openAcp(page);
  const toolbar = page.locator('.graph-toolbar');
  const bounds = await toolbar.boundingBox();
  assert(bounds, 'ACP toolbar is hidden');
  const controls = [];
  for (const id of ['workflows', 'add-node', 'project', 'acp-more']) {
    const control = await toolbar.locator(`#${id}`).boundingBox();
    assert(control, `Toolbar control #${id} is hidden`);
    assert(control.x >= bounds.x && control.x + control.width <= bounds.x + bounds.width,
      `Toolbar control #${id} overflows the toolbar`);
    controls.push(control.y + control.height / 2);
  }
  assert(Math.max(...controls) - Math.min(...controls) <= 4, 'ACP toolbar controls must fit on one row');
  assert.equal(await page.locator('#node-inspector').count(), 0, 'Legacy inspector must be absent');
  assert.equal(await nodes(page).count(), 3, 'Default ACP graph must have three steps');
  await page.waitForFunction(
    () => document.querySelector('#zoom-value').textContent.trim() === '100%',
    null, { timeout: TIMEOUT },
  );
  await openPage(page, 'assistant');
  assert.equal(await nav(page, 'assistant').getAttribute('aria-current'), 'page');
}

async function reg_04_acp_unscaled_popover_and_agent_model_filtering({ page }) {
  await openAcp(page);
  await page.locator('#zoom-out').click();
  assert.notEqual((await page.locator('#zoom-value').textContent()).trim(), '100%', 'Graph must be zoomed for this check');
  await openNode(page, 1);
  assert.equal(await page.locator('#world select').count(), 0, 'Graph canvas must not contain dropdowns');
  const { transform, width } = await popover(page).evaluate(element => ({
    transform: getComputedStyle(element).transform,
    width: element.getBoundingClientRect().width,
  }));
  assert.equal(transform, 'none', 'Node popover should remain unscaled');
  assert(width > 0 && width <= 320, `Unexpected popover width: ${width}px`);

  const preset = page.locator('#popover-model');
  const custom = page.locator('#inspector-model-custom');
  assert.equal(await custom.isVisible(), false, 'Custom model field must start hidden');
  await preset.selectOption('_custom');
  await custom.waitFor({ state: 'visible' });
  await preset.selectOption('auto');
  await custom.waitFor({ state: 'hidden' });

  await page.locator('#popover-close').click();
}

async function reg_05_in_place_workflow_save_and_no_native_dialogs({ page, cwd }) {
  // Seed a saved workflow through the real backend so the UI exercises rename on its existing ID.
  const steps = ['coordinator', 'agent', 'output'].map((kind, i) => ({
    id: `step-${i + 1}`, kind, label: `Step ${i + 1}`, config: { x: i * 276, y: 96 },
  }));
  const created = await ipc(page, 'workflow.create', {
    name: 'ACP workflow before rename',
    project: cwd,
    nodes: steps,
    edges: steps.slice(1).map((step, i) => ({ source: steps[i].id, target: step.id })),
  });
  assert(created.id, 'The saved workflow needs an ID');
  await page.reload();
  await page.locator('#connect #ide-list .ide-pill').first().waitFor({ state: 'visible' });
  await openAcp(page);
  const workflows = page.locator('#workflows');
  assert.equal(await page.locator('#project').getAttribute('title'), cwd);
  assert((await page.locator('#project').innerText()).endsWith(path.basename(cwd)));
  await page.locator('#acp-more').click();
  await page.locator('#acp-menu').waitFor({ state: 'visible' });
  assert(await page.locator('#auto-approve').isChecked(), 'Auto-approve should default to checked');
  await page.locator('#workflow-rename').click();
  const prompt = page.locator('#prompt-dialog');
  await prompt.waitFor({ state: 'visible' });
  const name = 'ACP regression workflow';
  await prompt.locator('#prompt-value').fill(name);
  await Promise.all([
    waitForIpc(page, 'workflow.rename'),
    prompt.locator('button[type="submit"]').click(),
  ]);
  await prompt.waitFor({ state: 'hidden' });
  await workflows.locator('option:checked').filter({ hasText: name }).waitFor({ state: 'attached' });

  assert.equal(await nodes(page).count(), 3);
  await openNode(page, 1);
  await openStepOptions(page);
  await page.locator('#inspector-add-next').click();
  assert.equal(await nodes(page).count(), 4, 'Add Next Step should insert a fourth step');
  await deleteSelectedNode(page, 3);

  const saved = await ipc(page, 'workflow.list');
  assert.equal(saved.length, 1, 'Renaming an existing workflow must not duplicate it');
  assert.equal(saved[0].id, created.id, 'Workflow rename must save in place');
  assert.equal(saved[0].name, name);
  assert.equal(await workflows.locator('option').count(), 1);
}

async function reg_06_seven_languages_clean_rendering({ page }) {
  await openPage(page, 'connect');
  // Start away from English so even the first selection must change the root language.
  await setLanguage(page, 'vi');
  for (const language of LANGUAGES) await setLanguage(page, language);
  await setLanguage(page, 'en');
  return { languages: LANGUAGES };
}

async function reg_07_real_live_cli_execution_no_echo({ page }) {
  await openAcp(page);
  const targets = await ideTargets(page);
  const models = await catalogModels(page);
  const options = await dock(page).locator('option').evaluateAll(items =>
    items.map(option => ({
      id: option.value,
      index: option.index,
      group: option.parentElement.label,
    })),
  );
  const available = targets.filter(target => target.kind === 'cli' && target.installed)
    .flatMap(target => modelsForAgent(models, target)
      .map(model => ({ ...model, agent: target.id })))
    .filter(model => model.reachable !== false &&
      !isFakeModel(model.id) && !['auto', 'local', '_custom', '_mixed'].includes(model.id) &&
      options.some(option => option.id === model.id));
  const preferred = CLI_PREFERENCES.map(([agent, id]) =>
    available.find(model => model.agent === agent && model.id === id)).find(Boolean);
  const selected = preferred ?? available[0];
  assert(selected, 'No installed CLI model in the ACP dock. Install and authenticate a supported CLI or use --skip-live-cli.');

  const before = await ipc(page, 'workflow.list');
  assert.equal(before.length, 1, 'Expected the saved workflow from the offline rename check');
  assert.equal(await nodes(page).count(), 3, 'The workflow should start with three steps');
  for (const index of [2, 1]) {
    await openNode(page, index);
    await deleteSelectedNode(page, index);
  }
  const matches = options.filter(option => option.id === selected.id);
  const modelOption = matches.length === 1 ? matches[0] : matches.find(option =>
    [selected.group, CLI_GROUP_LABELS[selected.agent]].includes(option.group));
  assert(modelOption, `Multiple dock model options exist for ${selected.agent}/${selected.id}`);
  await dock(page).selectOption({ index: modelOption.index });
  assert.equal(await dock(page).inputValue(), selected.id);

  const prompt = 'Compute 17 + 25. Reply with only the result as digits.';
  const run = await runWorkflow(page, prompt);
  assert.equal(run.executed_nodes?.length, 1, 'Expected a single workflow step to execute');
  const [stepId] = run.executed_nodes;
  assert.equal(run.node_meta?.[stepId]?.agent, selected.agent, 'Workflow must execute through the selected CLI');
  const output = (await nodes(page).first().locator('p').textContent()).trim();
  assert.notEqual(output, prompt, 'CLI output echoed the input prompt');
  assert(!/^Received locally/i.test(output), 'Workflow fell back to the local echo');
  assert.match(output, /\b42\b/, 'CLI output should contain the computed number 42');
  assert(Number((await page.locator('#token-count').innerText()).match(/\d+/)?.[0]) > 0,
    'A completed CLI workflow must report a positive token count');
  await nodes(page).first().locator('p').click();
  await popover(page).waitFor({ state: 'visible' });
  const popoverOutput = page.locator('#popover-output');
  await popoverOutput.waitFor({ state: 'visible' });
  assert.equal((await popoverOutput.textContent()).trim(), output, 'Node popover must show the computed response');
  assert.match(await page.locator('#popover-output-meta').innerText(), /\d+ tok.*\d+(?:\.\d+)? s/,
    'Node popover must show tokens and duration');
  await page.locator('#popover-copy-output').click();
  await page.waitForFunction(
    async () => (await navigator.clipboard.readText()).trim() ===
      document.querySelector('#popover-output').textContent.trim(),
    null, { timeout: TIMEOUT },
  );
  assert.equal(await page.locator('#workflows option').count(), 1, 'CLI execution created a duplicate workflow');
  const after = await ipc(page, 'workflow.list');
  assert.equal(after.length, 1, 'Backend stored a duplicate workflow after execution');
  assert.equal(after[0].id, before[0].id, 'Executing an edited workflow changed its ID');
  return { agent: selected.agent, model: selected.id, output, tokens: run.node_meta[stepId].tokens,
    durationMs: run.node_meta[stepId].duration_ms };
}

async function reg_08_multi_agent_model_switching({ page, skipLiveCli }) {
  await openAcp(page);
  const [models, targets] = await Promise.all([catalogModels(page), ideTargets(page)]);
  const agent = page.locator('#node-agent');
  const preset = page.locator('#popover-model');
  await openNode(page, 0);
  const choices = await optionValues(agent);
  for (const target of targets.filter(target => target.kind === 'cli')) {
    assert.equal(choices.includes(target.id), target.installed, `Unexpected agent availability for ${target.id}`);
  }
  const installed = targets.filter(target => target.kind === 'cli' && target.installed &&
    (Object.hasOwn(CLI_GROUP_LABELS, target.id) || modelsForAgent(models, target).length));
  if (!skipLiveCli) assert(installed.length > 0, 'No installed model-capable CLI to exercise');
  const checked = {};
  const missing = [];
  const dockChoices = [];
  for (const target of installed) {
    const previous = await preset.inputValue();
    await agent.selectOption(target.id);
    const expected = new Set(modelsForAgent(models, target).map(model => model.id));
    if (!expected.size) missing.push(target.id);
    const options = await preset.locator('option').evaluateAll(items => items
      .filter(option => !['auto', '_custom'].includes(option.value))
      .map(option => ({ id: option.value, label: option.textContent.trim() })));
    assert.deepEqual(new Set(options.map(option => option.id)), expected, `Unexpected models for ${target.id}`);
    assert.equal(options.length, expected.size, `Duplicate options for ${target.id}`);
    assert(options.every(({ id, label }) => id.trim() && label && !isFakeModel(id) &&
      !/undefined|null/i.test(label) && !/^(undefined|null)$/i.test(id)), `Invalid model options for ${target.id}`);
    if (!expected.has(previous)) assert.equal(await preset.inputValue(), 'auto', `Stale selection for ${target.id}`);
    if (!options.length) continue;
    const { id } = options[0];
    await preset.selectOption(id);
    assert.equal(await preset.inputValue(), id);
    assert((await nodes(page).first().locator('.node-model').getAttribute('title')).endsWith(id));
    if (await page.locator('#inspector-key-row').isVisible()) {
      assert(!/API key required/i.test(await page.locator('#inspector-key-status').innerText()),
        `${target.id}/${id} should use its CLI credentials`);
    }

    const dockIndex = await dock(page).locator('option').evaluateAll((items, { id, label }) => items
      .find(option => option.value === id && option.parentElement.label === label)?.index,
    { id, label: CLI_GROUP_LABELS[target.id] ?? target.name });
    assert(Number.isInteger(dockIndex), `Missing dock option for ${target.id}/${id}`);
    dockChoices.push({ id, agent: target.id, index: dockIndex });
    checked[target.id] = options.length;
  }
  for (const model of dockChoices) {
    await page.locator('#popover-close').click();
    await dock(page).selectOption({ index: model.index });
    await openNode(page, 0);
    assert.equal(await agent.inputValue(), model.agent, 'Dock selection must set the active step agent');
    assert.equal(await preset.inputValue(), model.id, 'Dock selection must set the active step model');
  }
  assert.equal(missing.length, 0, `No discovered models for ${missing.join(', ')}. Checked ${JSON.stringify(checked)}.`);
  return { cliModelsChecked: checked };
}

function git(cwd, ...args) {
  return execFileSync('git', args, {
    cwd, encoding: 'utf8', windowsHide: true, timeout: TIMEOUT, stdio: ['ignore', 'pipe', 'pipe'],
  }).trim();
}

function samePath(a, b) {
  const real = value => {
    try { return realpathSync.native(path.resolve(value)).toLowerCase(); } catch { return path.resolve(value).toLowerCase(); }
  };
  return typeof a === 'string' && typeof b === 'string' && real(a) === real(b);
}

async function setTheme(page, theme) {
  const root = page.locator(`html[data-theme="${theme}"]`);
  if (!await root.count()) await page.locator('#theme-toggle').click();
  await root.waitFor({ state: 'attached' });
  const { text, background } = await page.evaluate(() => {
    const context = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
    const luminance = color => {
      context.fillStyle = color;
      context.fillRect(0, 0, 1, 1);
      const [r, g, b] = Array.from(context.getImageData(0, 0, 1, 1).data, value => value / 255)
        .map(value => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const body = getComputedStyle(document.body);
    return { text: luminance(body.color), background: luminance(body.getPropertyValue('--bg').trim()) };
  });
  assert(theme === 'dark' ? text > background : text < background, `${THEMES[theme]} has inverted text and background`);
  const contrast = (Math.max(text, background) + 0.05) / (Math.min(text, background) + 0.05);
  assert(contrast >= 4.5, `${THEMES[theme]} text contrast is only ${contrast.toFixed(2)}:1`);
}

// Reads the topbar pill, refreshing real telemetry until the CPU sample is non-zero.
async function hudMetrics(page) {
  const pill = page.locator('#tp-hud-pill');
  await pill.waitFor({ state: 'visible' });
  const read = () => pill.evaluate(node => ['cpu', 'ram', 'commit'].map(name =>
    node.querySelector(`.tp-metric-${name}`)?.textContent.trim() ?? ''));
  const percent = text => Number(text.match(/(\d+)\s*%/)?.[1]);
  const deadline = Date.now() + 30_000;
  let texts = await read();
  while (!(percent(texts[0]) > 0 && percent(texts[1]) > 0 && /\d/.test(texts[2])) && Date.now() < deadline) {
    await page.evaluate(() => window.TetherHudPalette?.refreshTelemetry());
    await delay(1_000);
    texts = await read();
  }
  const commit = texts[2].match(/(\d+(?:\.\d+)?)\s*([GM])/);
  return {
    cpu: percent(texts[0]), ram: percent(texts[1]), texts,
    commitFreeMb: commit ? Number(commit[1]) * (commit[2] === 'G' ? 1024 : 1) : NaN,
  };
}
async function hudDrawer(page) {
  const drawer = page.locator('#tp-hud-drawer');
  if (await drawer.isHidden()) await page.locator('#tp-hud-pill').click();
  await drawer.locator('.tp-row').waitFor({ state: 'visible' });
  return drawer.evaluate(node => {
    const { _strings: strings, _languages: languages } = window.TetherHudPalette;
    const label = key => strings[key][Math.max(0, languages.indexOf(document.documentElement.lang))];
    const rows = new Map([...node.querySelectorAll('.tp-row small')].map(small =>
      [small.textContent.trim(), small.nextElementSibling?.textContent.trim() ?? '']));
    return {
      gpu: rows.get(label('gpu')), lan: rows.get(label('lan')),
      chips: [...node.querySelectorAll('.tp-chip')].map(chip => chip.textContent.trim()),
      noProcesses: node.textContent.includes(label('noProcesses')),
    };
  });
}

// Reports topbar controls that overflow the bar or the viewport.
function topbarOverflow(page) {
  return page.locator('#tp-hud-pill').evaluate(pill => {
    const bar = pill.closest('header, .topbar, #topbar') ?? pill.parentElement.parentElement;
    const width = document.documentElement.clientWidth;
    const offenders = [...bar.children, pill, document.querySelector('#tp-cmdk-btn')].filter(node => {
      if (!node) return false;
      const box = node.getBoundingClientRect();
      return box.width > 0 && getComputedStyle(node).visibility !== 'hidden' && (box.left < -1 || box.right > width + 1);
    }).map(node => node.id || node.className || node.tagName);
    return {
      bar: bar.scrollWidth - bar.clientWidth,
      page: document.documentElement.scrollWidth - width,
      offenders,
      pillVisible: pill.getBoundingClientRect().width > 0,
    };
  });
}

function assertRealRadar(radar, label) {
  assert.equal(radar?.is_git_repo, true, `${label} must report a Git repository`);
  assert(typeof radar.branch === 'string' && radar.branch.trim(), `${label} needs a branch`);
  assert(/^[0-9a-f]{7,40}$/i.test(radar.head_sha ?? ''), `${label} needs a HEAD SHA`);
  assert(Array.isArray(radar.recent_commits) && radar.recent_commits.length > 0, `${label} needs commit history`);
  assert(radar.recent_commits.every(commit => /^[0-9a-f]{7,40}$/i.test(commit.sha) && commit.subject),
    `${label} has invalid commits`);
  assert(Array.isArray(radar.tech_stack) && radar.tech_stack.length > 0, `${label} needs a tech stack`);
}
const ownedBy = (model, agent) => [model.agent, model.provider, model.group]
  .some(owner => owner && canonicalAgent(owner) === canonicalAgent(agent));

function assertTemplatesBound(templates, models, label) {
  assert(Array.isArray(templates) && templates.length === 4, `${label} must return 4 blueprints`);
  assert.equal(new Set(templates.map(template => template.id)).size, 4, `${label} has duplicate blueprint IDs`);
  const bound = [];
  for (const template of templates) {
    const steps = template.graph?.nodes ?? [];
    assert(steps.length > 0, `${template.id} has no steps`);
    for (const { config = {} } of steps) {
      if (!config.model) continue;
      assert(!isFakeModel(config.model), `${template.id} binds fake model ${config.model}`);
      assert(models.some(model => model.id === config.model && ownedBy(model, config.agent)),
        `${template.id} binds undiscovered model ${config.agent}/${config.model}`);
      bound.push(`${config.agent}/${config.model}`);
    }
  }
  const usable = models.filter(model => model.reachable !== false && !['auto', 'local', '_custom'].includes(model.id));
  if (usable.length) assert(bound.length > 0, `${label} must bind discovered models`);
  return bound;
}

async function showAcp(page, graphName) {
  // The Lab's loadAcpGraph bridge action navigates to ACP itself.
  await page.locator('#acp').waitFor({ state: 'visible' });
  assert.equal(await nav(page, 'acp').getAttribute('aria-current'), 'page');
  await page.locator('#workflows option:checked').filter({ hasText: graphName }).waitFor({ state: 'attached' });
}

async function assertGraphModels(page) {
  const titles = await nodes(page).locator('.node-model').evaluateAll(items => items.map(item => item.title || ''));
  for (const title of titles) {
    assert(!title.split(/[\s·/|]+/).some(part => part && isFakeModel(part)), `Fake model in ACP step: ${title}`);
  }
  return titles;
}

// Opens a Mission Lab tab and returns a fresh IPC reply, rescanning when the tab reused cached data.
async function openLabTab(page, tab, method, refresh) {
  const loaded = waitForIpc(page, method, DISCOVERY_TIMEOUT);
  loaded.catch(() => {});
  if (!await page.locator('#lab').isVisible()) {
    await Promise.all([waitForIpc(page, 'model.catalog', DISCOVERY_TIMEOUT), openPage(page, 'lab')]);
  }
  const button = page.locator(`#tp-tabbtn-${tab}`);
  if (await button.getAttribute('aria-selected') !== 'true') await button.click();
  await page.locator(`#tp-tab-${tab}`).waitFor({ state: 'visible' });
  const first = await Promise.race([loaded, delay(3_000).then(() => null)]);
  if (first) return first;
  const refreshButton = page.locator(`#${refresh}`);
  if (!await refreshButton.isEnabled()) return loaded;
  const [reply] = await Promise.all([loaded, refreshButton.click()]);
  return reply;
}
async function reg_09_live_hardware_telemetry_hud({ page }) {
  await page.setViewportSize(DESKTOP);
  await openPage(page, 'connect');
  await setTheme(page, 'dark');
  const telemetry = await ipc(page, 'system.telemetry');
  for (const key of ['ram_total_mb', 'ram_used_mb', 'commit_limit_mb', 'commit_used_mb', 'commit_free_mb']) {
    assert(Number(telemetry?.[key]) > 0, `system.telemetry ${key} must be a positive measured value`);
  }
  assert(Number.isFinite(telemetry.cpu_percent), 'system.telemetry cpu_percent must be numeric');
  const hud = await hudMetrics(page);
  assert(hud.cpu > 0 && hud.cpu <= 100, `HUD CPU must be non-zero: ${hud.texts[0]}`);
  assert(hud.ram > 0 && hud.ram <= 100, `HUD RAM must be non-zero: ${hud.texts[1]}`);
  assert(Math.abs(hud.ram - telemetry.ram_percent) <= 15, `HUD RAM ${hud.ram}% differs from ${telemetry.ram_percent}%`);
  assert(hud.commitFreeMb > 0, `HUD commit must show free memory: ${hud.texts[2]}`);
  assert(Math.abs(hud.commitFreeMb - telemetry.commit_free_mb) <= Math.max(2_048, telemetry.commit_free_mb * 0.25),
    `HUD commit ${hud.texts[2]} differs from ${telemetry.commit_free_mb} MB`);

  const drawer = await hudDrawer(page);
  const latest = await ipc(page, 'system.telemetry');
  assert(drawer.gpu && drawer.gpu !== '—', 'HUD drawer must show the GPU');
  if (latest.gpu_name) assert.equal(drawer.gpu, latest.gpu_name.trim(), 'HUD drawer GPU must match telemetry');
  const ips = (latest.lan_ips ?? []).map(ip => typeof ip === 'string' ? ip : ip?.ip ?? ip?.address);
  assert(ips.length > 0, 'system.telemetry must report a LAN IP');
  for (const ip of ips) assert(drawer.lan?.includes(ip), `HUD drawer is missing LAN IP ${ip}`);
  const tracked = new Set([...telemetry.ai_processes ?? [], ...latest.ai_processes ?? []].map(proc => proc.name));
  if (tracked.size) {
    assert(drawer.chips.length > 0, 'HUD drawer must list tracked AI processes');
    for (const chip of drawer.chips) {
      const name = chip.match(/^(.+?) ×\d+/)?.[1];
      assert(name && tracked.has(name), `HUD drawer shows an untracked process chip: ${chip}`);
    }
  } else {
    assert(drawer.noProcesses, 'HUD drawer must say that no AI process is running');
  }
  await page.keyboard.press('Escape');
  await page.locator('#tp-hud-drawer').waitFor({ state: 'hidden' });

  const layouts = [];
  for (const theme of ['dark', 'light']) {
    await page.setViewportSize(DESKTOP);
    await setTheme(page, theme);
    for (const viewport of VIEWPORTS) {
      await page.setViewportSize(viewport);
      const layout = await topbarOverflow(page);
      const where = `${THEMES[theme]} at ${viewport.width}x${viewport.height}`;
      assert(layout.pillVisible, `HUD pill hidden in ${where}`);
      assert(layout.bar <= 1 && layout.page <= 1 && !layout.offenders.length,
        `Topbar overflows in ${where}: ${JSON.stringify(layout)}`);
      layouts.push(where);
    }
  }
  await page.setViewportSize(DESKTOP);
  await setTheme(page, 'dark');
  return { cpu: hud.cpu, ram: hud.ram, commit: hud.texts[2], gpu: drawer.gpu, lanIps: ips.length,
    aiProcesses: drawer.chips.length, layouts: layouts.length };
}
async function reg_10_cmdk_palette_and_keyboard_shortcuts({ page }) {
  await openPage(page, 'connect');
  const palette = page.locator('#tp-cmdk-dialog');
  const input = page.locator('#tp-cmdk-input');
  const items = palette.locator('.tp-cmdk-item');
  const isOpen = dialog => dialog.evaluate(node => node.open);
  const blur = () => page.evaluate(() => document.activeElement?.blur());

  await blur();
  await page.keyboard.press('Control+k');
  await palette.waitFor({ state: 'visible' });
  assert(await isOpen(palette), 'Control+K must open the command palette');
  await page.waitForFunction(() => document.activeElement?.id === 'tp-cmdk-input');
  const total = await items.count();
  assert(total > 10, `Command palette lists only ${total} commands`);
  await page.keyboard.press('Escape');
  await palette.waitFor({ state: 'hidden' });

  await page.locator('#tp-cmdk-btn').click();
  await palette.waitFor({ state: 'visible' });
  const target = await page.evaluate(() => window.TetherHudPalette.searchItems('').find(item => item.id === 'nav.lab'));
  assert(target, 'Command palette must offer navigation to the lab page');
  await input.fill('zzqx no such command 0451');
  await palette.locator('.tp-cmdk-empty').waitFor({ state: 'visible' });
  assert.equal(await items.count(), 0, 'A query with no match must hide every command');
  await input.fill(target.label);
  await page.waitForFunction(label => [...document.querySelectorAll('#tp-cmdk-list .tp-cmdk-item')]
    .some(item => item.firstElementChild?.textContent === label), target.label);
  const filtered = await items.count();
  assert(filtered > 0 && filtered < total, `Filtering kept ${filtered} of ${total} commands`);
  const selected = () => palette.locator('.tp-cmdk-item[aria-selected="true"] > span').first().textContent();
  for (let step = 0; step < filtered && await selected() !== target.label; step++) {
    await page.keyboard.press('ArrowDown');
  }
  assert.equal(await selected(), target.label, 'Arrow keys must select the lab command');
  await page.keyboard.press('Enter');
  await palette.waitFor({ state: 'hidden' });
  await page.locator('#lab').waitFor({ state: 'visible' });
  assert.equal(await page.locator('#nav-lab[data-page="lab"]').getAttribute('aria-current'), 'page',
    'Palette Enter must switch to lab');

  const help = page.locator('#tp-shortcuts-dialog');
  await blur();
  await page.keyboard.press('?');
  await help.waitFor({ state: 'visible' });
  assert(await isOpen(help), '? must open the keyboard shortcuts dialog');
  const shortcuts = await help.locator('.tp-sc-list dt').count();
  assert(shortcuts >= 4, `Shortcuts dialog lists only ${shortcuts} shortcuts`);
  await page.keyboard.press('Escape');
  await help.waitFor({ state: 'hidden' });
  assert(!await isOpen(help) && !await isOpen(palette), 'Escape must close every palette dialog');
  return { commands: total, filtered, shortcuts };
}
// Turns the isolated workspace into a real Git repository with a Rust and Node.js stack and one dirty file.
function prepareRadarWorkspace(cwd) {
  if (!existsSync(path.join(cwd, '.git'))) {
    git(cwd, '-c', `init.defaultBranch=${RADAR_BRANCH}`, 'init', '--quiet');
    writeFileSync(path.join(cwd, '.gitignore'), 'data/\nserver.json\n');
    writeFileSync(path.join(cwd, 'Cargo.toml'), '[package]\nname = "reg-11-radar"\nversion = "0.1.0"\nedition = "2021"\n');
    writeFileSync(path.join(cwd, 'package.json'), '{\n  "name": "reg-11-radar",\n  "private": true\n}\n');
    writeFileSync(path.join(cwd, 'README.md'), '# Radar workspace\n');
    git(cwd, 'add', '.gitignore', 'Cargo.toml', 'package.json', 'README.md');
    git(cwd, '-c', 'user.name=E2E Regression', '-c', 'user.email=e2e@localhost', '-c', 'commit.gpgsign=false',
      'commit', '--quiet', '-m', 'Seed radar regression workspace');
    writeFileSync(path.join(cwd, 'README.md'), '# Radar workspace\n\nA tracked change for the diff review.\n');
  }
  return { branch: git(cwd, 'rev-parse', '--abbrev-ref', 'HEAD'), head: git(cwd, 'rev-parse', 'HEAD') };
}

async function reg_11_lab_git_radar_and_chained_blueprints({ page, cwd }) {
  // The checkout that contains this suite must be reported exactly as git sees it.
  const repo = await ipc(page, 'git.radar', { workdir: REPO_ROOT });
  assertRealRadar(repo, 'Repository radar');
  assert.equal(repo.branch, git(REPO_ROOT, 'rev-parse', '--abbrev-ref', 'HEAD'), 'Repository radar branch');
  const head = git(REPO_ROOT, 'rev-parse', 'HEAD');
  assert(head.startsWith(repo.head_sha.toLowerCase()), 'Repository radar HEAD must match git rev-parse HEAD');
  assert(head.startsWith(repo.recent_commits[0].sha.toLowerCase()), 'Repository radar must list HEAD first');
  assert(repo.tech_stack.includes('Rust'), `Repository tech stack misses Rust: ${repo.tech_stack}`);
  if (existsSync(path.join(REPO_ROOT, 'package.json'))) assert(repo.tech_stack.includes('Node.js'));

  const fixture = prepareRadarWorkspace(cwd);
  const radar = await openLabTab(page, 'radar', 'git.radar', 'tp-radar-refresh');
  assertRealRadar(radar, 'Lab radar');
  assert(samePath(radar.root, cwd), 'Lab radar must use the ACP project directory');
  assert.equal(radar.branch, fixture.branch, 'Lab radar branch');
  assert(fixture.head.startsWith(radar.head_sha.toLowerCase()), 'Lab radar HEAD');
  for (const tech of ['Rust', 'Node.js']) assert(radar.tech_stack.includes(tech), `Lab radar misses ${tech}`);
  assert(radar.files.some(file => file.path === 'README.md'), 'Lab radar must list the modified README.md');
  await page.waitForFunction(branch => document.querySelector('#tp-radar-hud')?.innerText.includes(branch),
    radar.branch, { timeout: TIMEOUT });
  const hudText = await page.locator('#tp-radar-hud').innerText();
  for (const tech of radar.tech_stack) assert(hudText.includes(tech), `Radar HUD misses tech ${tech}`);
  const commitsText = await page.locator('#tp-radar-commits').innerText();
  const [latest] = radar.recent_commits;
  assert(commitsText.includes(latest.subject), `Radar commits miss "${latest.subject}"`);
  assert(commitsText.includes(latest.sha.slice(0, 7)), `Radar commits miss ${latest.sha}`);
  if (radar.files.length) {
    assert((await page.locator('#tp-radar-files').innerText()).includes(radar.files[0].path), 'Radar files list');
  }
  for (const id of ['tp-radar-send-chat', 'tp-radar-send-acp']) {
    assert(await page.locator(`#${id}`).isEnabled(), `Diff control #${id} must be enabled`);
  }
  // "Review Diff" builds a three-step review pipeline in ACP from the scanned changes.
  await page.locator('#tp-radar-send-acp').click();
  await showAcp(page, 'Diff Review Pipeline');
  await page.waitForFunction(() => document.querySelectorAll('#nodes .graph-node').length === 3, null,
    { timeout: TIMEOUT });
  await openNode(page, 0);
  await openStepOptions(page);
  assert.match(await page.locator('#inspector-prompt').inputValue(), /code review pipeline/i,
    'Review Diff must load the review pipeline prompt');
  await page.locator('#popover-close').click();
  const reviewSteps = await assertGraphModels(page);

  const models = await catalogModels(page);
  const reply = await openLabTab(page, 'blueprints', 'workflow.templates', 'tp-bp-refresh');
  const templates = reply?.templates ?? reply;
  const bound = assertTemplatesBound(templates, models, 'workflow.templates');
  const cards = page.locator('#tp-bp-gallery article');
  await page.waitForFunction(() => document.querySelectorAll('#tp-bp-gallery article').length === 4, null,
    { timeout: TIMEOUT });
  for (const chip of await cards.locator('.tp-lab-chip.tp-lab-mono').allTextContents()) {
    assert(!chip.split(/[\s·]+/).some(part => part && isFakeModel(part)), `Fake model on a blueprint card: ${chip}`);
  }
  const [blueprint] = templates;
  await cards.first().locator('button.tp-lab-primary').first().click();
  await showAcp(page, blueprint.graph.name);
  await page.waitForFunction(count => document.querySelectorAll('#nodes .graph-node').length === count,
    blueprint.graph.nodes.length, { timeout: TIMEOUT });
  const titles = await assertGraphModels(page);
  for (const [index, { config = {} }] of blueprint.graph.nodes.entries()) {
    if (config.model) assert(titles[index]?.endsWith(config.model), `Step ${index + 1} must use ${config.model}`);
  }
  return { branch: radar.branch, commits: radar.recent_commits.length, tech: radar.tech_stack,
    reviewSteps: reviewSteps.length, blueprints: templates.map(template => template.id), boundModels: bound.length };
}
function arenaKey(label) {
  const [owner, ...rest] = label.split(' · ');
  return rest.length ? { label, agent: canonicalAgent(owner.trim()), id: rest.join(' · ').trim() }
    : { label, agent: '', id: owner.trim() };
}

async function arenaContestants(page) {
  await page.waitForFunction(() => document.querySelector('#tp-arena-models .tp-lab-pill, #tp-arena-models .tp-lab-empty'),
    null, { timeout: DISCOVERY_TIMEOUT });
  const labels = await page.locator('#tp-arena-models .tp-lab-pill > span').allTextContents();
  return labels.map(label => arenaKey(label.trim()));
}

// Prefers the fast CLI models, then fills up with distinct agents.
function pickArenaPair(contestants, targets) {
  const installedCli = new Set(targets.filter(target => target.kind === 'cli' && target.installed)
    .map(target => canonicalAgent(target.id)));
  const eligible = contestants.filter(item => installedCli.has(item.agent));
  const picks = [];
  const add = item => { if (item && picks.length < 2 && !picks.includes(item)) picks.push(item); };
  for (const [agent, id] of ARENA_PREFERENCES) {
    add(eligible.find(item => item.agent === agent && item.id === id && !picks.some(pick => pick.agent === agent)));
  }
  for (const item of eligible) if (!picks.some(pick => pick.agent === item.agent)) add(item);
  for (const item of eligible) add(item);
  return picks;
}

async function runArenaUi(page, picks, { prompt = ARENA_PROMPT, judge = null } = {}) {
  const wanted = new Set(picks.map(pick => pick.label));
  for (const pill of await page.locator('#tp-arena-models .tp-lab-pill').all()) {
    const label = (await pill.locator('span').first().textContent()).trim();
    await pill.locator('input[type="checkbox"]').setChecked(wanted.has(label));
  }
  await page.locator('#tp-arena-prompt').fill(prompt);
  const select = page.locator('#tp-arena-judge');
  const value = judge ? await select.locator('option').evaluateAll((options, label) =>
    options.find(option => option.textContent.trim() === label)?.value, judge.label) : 'none';
  assert(value, `Missing arena judge option for ${judge?.label}`);
  await select.selectOption(value);
  const [result] = await Promise.all([
    waitForIpc(page, 'arena.run', RUN_TIMEOUT * (judge ? 2 : 1)),
    page.locator('#tp-arena-run').click(),
  ]);
  await page.waitForFunction(count =>
    document.querySelectorAll('#tp-arena-grid article.tp-lab-racer:not(.is-racing)').length === count,
  picks.length, { timeout: TIMEOUT });
  return result;
}
async function reg_12_multi_agent_arena_live_catalog_and_history({ page, skipLiveCli }) {
  const [models, targets] = await Promise.all([catalogModels(page), ideTargets(page)]);
  await openLabTab(page, 'arena', 'arena.list', 'tp-arena-history-refresh');
  const contestants = await arenaContestants(page);
  assert.equal(new Set(contestants.map(item => item.label)).size, contestants.length, 'Duplicate arena contestants');
  for (const { label, agent, id } of contestants) {
    assert(!isFakeModel(id) && !/^(undefined|null)$/i.test(id), `Fake arena contestant: ${label}`);
    assert(models.some(model => model.id === id && model.reachable !== false && (!agent || ownedBy(model, agent))),
      `Arena lists an undiscovered model: ${label}`);
    const target = targets.find(item => item.id === agent);
    assert(!target || target.installed, `Arena lists a model for uninstalled ${agent}`);
  }
  const judges = await page.locator('#tp-arena-judge option').evaluateAll(options => options
    .filter(option => !['none', 'auto'].includes(option.value)).map(option => option.textContent.trim()));
  assert.deepEqual(judges, contestants.map(item => item.label), 'Arena judge choices must match the live contestants');

  let result = null;
  if (!skipLiveCli) {
    const picks = pickArenaPair(contestants, targets);
    assert.equal(picks.length, 2, 'The arena needs two installed, reachable CLI models. Use --skip-live-cli to skip.');
    result = await runArenaUi(page, picks);
    assert.equal(result.results?.length, 2, 'arena.run must return both contestants');
    for (const item of result.results) {
      const tag = `${item.agent}/${item.model}`;
      assert.equal(item.ok, true, `${tag} failed: ${item.error}`);
      assert(picks.some(pick => pick.id === item.model && (!pick.agent || pick.agent === canonicalAgent(item.agent))),
        `Unexpected contestant ${tag}`);
      assert(item.duration_ms > 0 && item.tokens > 0 && item.tokens_per_sec > 0,
        `${tag} must report real duration, tokens and speed: ${JSON.stringify(item)}`);
      assert.match(item.output.trim(), /\b42\b/, `${tag} did not answer 42`);
      assert.notEqual(item.output.trim(), ARENA_PROMPT, `${tag} echoed the prompt`);
    }
    assert(result.wall_ms > 0, 'arena.run must report wall time');
    const cards = page.locator('#tp-arena-grid article.tp-lab-racer');
    for (const card of await cards.all()) {
      assert.match(await card.locator('pre.tp-lab-out').innerText(), /\b42\b/, 'Arena card must show 42');
      assert.match(await card.innerText(), /\d+(?:\.\d+)?\s*m?s\b[\s\S]*tok\/s/, 'Arena card must show time and tok/s');
    }
    assert.equal(await page.locator('#tp-arena-grid .tp-lab-badge.fast').count(), 1, 'Exactly one fastest badge');
    assert.equal(result.judge, null, 'This Arena run has no judge');
    assert(await page.locator('#tp-arena-judge-box').isHidden(), 'Arena must hide the verdict for an unjudged run');
    const history = await ipc(page, 'arena.list', { limit: 10 });
    const [saved] = history?.runs ?? [];
    assert.equal(saved?.id, result.id, 'arena.list must persist the latest run first');
    assert.equal(saved.contestants?.length, 2, 'Persisted run must keep both contestants');
    await page.locator('#tp-arena-history .tp-lab-hrow').first().waitFor({ state: 'visible' });
  }
  const [cleared] = await Promise.all([waitForIpc(page, 'arena.clear'), page.locator('#tp-arena-clear').click()]);
  assert.equal(cleared?.cleared, true, 'arena.clear must confirm');
  assert.equal((await ipc(page, 'arena.list', { limit: 10 }))?.runs?.length, 0, 'arena.clear must empty history');
  await page.waitForFunction(() => !document.querySelector('#tp-arena-history .tp-lab-hrow'));
  return { contestants: contestants.length, live: result && result.results.map(item => ({
    agent: item.agent, model: item.model, ms: item.duration_ms, tokens: item.tokens, tps: item.tokens_per_sec })) };
}
async function bridgeFetch(base, route, { ticket, method = 'GET', body, timeout = DISCOVERY_TIMEOUT } = {}) {
  const headers = { accept: 'application/json' };
  if (ticket) headers['X-Peer-Ticket'] = ticket;
  if (body !== undefined) headers['content-type'] = 'application/json';
  const response = await fetch(new URL(route, base), {
    method, headers, redirect: 'manual', signal: AbortSignal.timeout(timeout),
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await response.text();
  let json = null;
  try { json = JSON.parse(text); } catch { /* Auth rejections may have an empty body. */ }
  return { status: response.status, type: response.headers.get('content-type') ?? '', json };
}

// The invite always advertises the bound HTTP port, even without a LAN interface.
// share.discovery.address is the UDP discovery socket.
function bridgeCandidates(invite, discovery) {
  const hosts = [discovery.lan_address, ...invite.lan_addrs].filter(Boolean);
  const loopback = hosts.map(host => `127.0.0.1:${host.split(':').pop()}`);
  return new Set([...loopback, ...hosts]);
}

async function reg_13_mobile_bridge_v2_auth_and_routes({ page }) {
  let discovery = await ipc(page, 'share.discovery');
  // The UDP address indicates that the sharing host is running, including on loopback-only PCs.
  const sharing = Boolean(discovery.address || discovery.lan_address);
  let deviceId;
  try {
    if (!sharing) {
      assert.equal((await ipc(page, 'share.set', { enabled: true })).enabled, true);
      discovery = await ipc(page, 'share.discovery');
    }
    const { qr_payload: payload } = await ipc(page, 'share.invite', { ttl_sec: 300 });
    const invite = JSON.parse(payload);
    assert(Array.isArray(invite.lan_addrs) && invite.lan_addrs.length > 0, 'Invite must advertise the sharing listener');
    const prefix = '/api/mobile/v2/';
    let base;
    for (const host of bridgeCandidates(invite, discovery)) {
      const probe = await bridgeFetch(`http://${host}`, prefix + 'ping', { timeout: 3_000 }).catch(() => null);
      if ([401, 403].includes(probe?.status)) { base = host; break; }
    }
    assert(base, 'No mobile bridge port guards /api/mobile/v2/ping with X-Peer-Ticket');
    const url = `http://${base}`;
    const routes = ['ping', 'telemetry', 'catalog', `git-radar?workdir=${encodeURIComponent(REPO_ROOT)}`, 'acp/templates'];
    const postRoutes = ['acp/run', 'arena/run', 'quick-action'];
    for (const ticket of [undefined, 'not-a-valid-ticket']) {
      const why = ticket ? 'an invalid ticket' : 'no ticket';
      for (const route of routes) {
        const { status } = await bridgeFetch(url, prefix + route, { ticket });
        assert([401, 403].includes(status), `${route} with ${why} returned HTTP ${status}`);
      }
      for (const route of postRoutes) {
        const { status } = await bridgeFetch(url, prefix + route, { ticket, method: 'POST', body: {} });
        assert([401, 403].includes(status), `${route} with ${why} returned HTTP ${status}`);
      }
    }

    const paired = await ipc(page, 'viewer.pair', { address: base, invite });
    deviceId = paired.device_id;
    assert(typeof deviceId === 'string' && deviceId, 'Pairing must return the device ID');
    const ticket = paired.peer_ticket;
    assert(typeof ticket === 'string' && ticket.length >= 16, 'Pairing must issue a peer ticket');
    const get = async route => {
      const reply = await bridgeFetch(url, prefix + route, { ticket });
      assert.equal(reply.status, 200, `${route.split('?')[0]} HTTP status`);
      assert.match(reply.type, /application\/json/, `${route.split('?')[0]} content type`);
      assert.equal(reply.json?.ok, true, `${route.split('?')[0]} must reply ok`);
      return reply.json;
    };
    const ping = await get(routes[0]);
    assert(Math.abs(ping.server_time_ms - Date.now()) < 300_000, 'ping must return the PC clock');
    const { telemetry } = await get(routes[1]);
    for (const key of ['ram_total_mb', 'commit_limit_mb']) assert(Number(telemetry?.[key]) > 0, `telemetry ${key}`);
    assert(Number.isFinite(telemetry.cpu_percent), 'telemetry cpu_percent');
    const catalog = await get(routes[2]);
    const [targets, models] = await Promise.all([ideTargets(page), catalogModels(page)]);
    assert(Array.isArray(catalog.installed_ides) && Array.isArray(catalog.models), 'catalog must list IDEs and models');
    assert.deepEqual(new Set(catalog.installed_ides.filter(ide => ide.installed).map(ide => ide.id)),
      new Set(targets.filter(target => target.installed).map(target => target.id)),
      'Mobile catalog must report the same installed IDEs as ide.scan');
    for (const ide of catalog.installed_ides) {
      const target = targets.find(target => target.id === ide.id);
      assert(target, `Mobile catalog lists an unknown IDE ${ide.id}`);
      assert.equal(ide.installed, target.installed, `Mobile catalog installation state for ${ide.id}`);
    }
    for (const model of catalog.models) {
      const { agent, model: id } = model;
      assert(typeof id === 'string' && id && !isFakeModel(id) &&
        models.some(item => item.id === id && item.reachable !== false && ownedBy(item, agent)),
        `Mobile catalog lists an undiscovered model ${agent}/${id}`);
    }
    const { radar } = await get(routes[3]);
    assertRealRadar(radar, 'Mobile git radar');
    assert.equal(radar.branch, git(REPO_ROOT, 'rev-parse', '--abbrev-ref', 'HEAD'), 'Mobile git radar branch');
    const acp = await get(routes[4]);
    assertTemplatesBound(acp.templates, models, 'Mobile ACP templates');
    assert(Array.isArray(acp.history), 'Mobile ACP templates must include run history');
    for (const body of [{ action: 'format_disk' }, {}]) {
      const reply = await bridgeFetch(url, prefix + 'quick-action', { ticket, method: 'POST', body });
      assert.equal(reply.status, 400, `quick-action ${JSON.stringify(body)} must be rejected`);
      assert.equal(reply.json?.ok, false, 'Rejected quick-action must reply ok: false');
    }
    await ipc(page, 'share.device.revoke', { id: deviceId });
    deviceId = null;
    const revoked = await bridgeFetch(url, prefix + 'ping', { ticket });
    assert([401, 403].includes(revoked.status), `A revoked ticket returned HTTP ${revoked.status}`);
    return { port: new URL(url).port, routes: routes.length + postRoutes.length,
      models: catalog.models.length, ides: catalog.installed_ides.length, branch: radar.branch };
  } finally {
    try {
      if (deviceId) await ipc(page, 'share.device.revoke', { id: deviceId });
    } finally {
      if (!sharing) assert.equal((await ipc(page, 'share.set', { enabled: false })).enabled, false);
    }
  }
}
const regressions = [
  reg_01_strict_installed_ides_only,
  reg_02_zero_hardcoded_fake_models_and_no_fake_vision_buttons,
  reg_03_acp_persistent_rail_and_single_row_toolbar,
  reg_04_acp_unscaled_popover_and_agent_model_filtering,
  reg_05_in_place_workflow_save_and_no_native_dialogs,
  reg_06_seven_languages_clean_rendering,
  reg_07_real_live_cli_execution_no_echo,
  reg_08_multi_agent_model_switching,
  reg_09_live_hardware_telemetry_hud,
  reg_10_cmdk_palette_and_keyboard_shortcuts,
  reg_11_lab_git_radar_and_chained_blueprints,
  reg_12_multi_agent_arena_live_catalog_and_history,
  reg_13_mobile_bridge_v2_auth_and_routes,
];

async function main() {
  const options = parseArgs(process.argv.slice(2));
  const exe = path.resolve(process.env.TETHERPANE_EXE || path.join(__dirname, '../../target/debug/TetherPane.exe'));
  if (!options.url) {
    assert(fileExists(exe), `TetherPane executable not found at ${exe}. Build the debug EXE or set TETHERPANE_EXE.`);
  }
  const { chromium } = loadPlaywright();
  let artifactsDir = options.artifactsDir;
  if (options.keepArtifacts && !artifactsDir) {
    artifactsDir = await mkdtemp(path.join(os.tmpdir(), 'tetherpane-e2e-artifacts-'));
  }
  if (artifactsDir) await mkdir(artifactsDir, { recursive: true });

  const cwd = await mkdtemp(path.join(os.tmpdir(), 'tetherpane-e2e-'));
  const descriptor = path.join(cwd, 'server.json');
  const dataRoot = path.join(cwd, 'data');
  const child = options.url ? null : spawn(exe, ['--ui-server', descriptor, '--data-root', dataRoot], {
    cwd,
    windowsHide: true,
    stdio: 'ignore',
    env: uiServerEnv(),
  });
  const exited = child && new Promise(resolve => {
    let error;
    child.once('error', cause => { error = cause; });
    child.once('close', (code, signal) => resolve({ code, signal, error }));
  });
  let server;
  let browser;
  let forwarder;
  const errorText = error => {
    const token = server?.token || options.url?.searchParams.get('token');
    return token ? error.message.replaceAll(token, '[redacted]') : error.message;
  };
  const report = summary => console.log(JSON.stringify(summary));
  try {
    server = child && await waitForServer(descriptor, exited);
    let url = options.url ?? new URL(server.url);
    if (options.port && Number(url.port) !== options.port) {
      forwarder = forwardServer(url, options.port);
      forwarder.listen(options.port, '127.0.0.1');
      await once(forwarder, 'listening');
      url = new URL(url.pathname + url.search, `http://127.0.0.1:${options.port}`);
    }
    browser = await chromium.launch({ headless: true });
    const context = await browser.newContext({
      viewport: DESKTOP,
      permissions: ['clipboard-read', 'clipboard-write'],
    });
    const page = await context.newPage();
    page.setDefaultTimeout(TIMEOUT);
    const monitor = monitorPage(page);
    const response = await monitor.race(page.goto(url.href, { waitUntil: 'domcontentloaded', timeout: 30_000 }));
    assert(response?.ok(), `UI server returned HTTP ${response?.status()}`);
    await monitor.race(page.locator('#connect #ide-list .ide-pill').first().waitFor({
      state: 'visible', timeout: DISCOVERY_TIMEOUT,
    }));
    const existing = await monitor.race(ipc(page, 'workflow.list'));
    assert.equal(existing.length, 0, 'Regressions require a fresh UI server with an isolated data root');
    for (const test of regressions) {
      if (options.skipLiveCli && test === reg_07_real_live_cli_execution_no_echo) {
        report({ test: test.name, status: 'skipped', reason: '--skip-live-cli' });
        continue;
      }
      if (monitor.failure) {
        report({ test: test.name, status: 'blocked', reason: 'Fatal browser error in a previous check' });
        continue;
      }
      const started = Date.now();
      const summary = { test: test.name, status: 'passed' };
      try {
        const details = await monitor.race(test({ page, cwd, skipLiveCli: options.skipLiveCli }));
        if (details) summary.details = details;
      } catch (error) {
        summary.status = 'failed';
        summary.error = errorText(error);
        const notice = page.locator('#notice.error:visible');
        if (await notice.isVisible()) summary.appError = errorText(new Error(await notice.textContent()));
        process.exitCode = 1;
      }
      if (artifactsDir) {
        const screenshot = path.join(artifactsDir, `${test.name}-${summary.status}.png`);
        try {
          await page.screenshot({ path: screenshot, timeout: 3_000 });
          summary.screenshot = screenshot;
        } catch (error) {
          summary.screenshotError = errorText(error);
        }
      }
      if (monitor.failure && summary.status === 'passed') {
        summary.status = 'failed';
        summary.error = errorText(monitor.failure);
        process.exitCode = 1;
      }
      report({ ...summary, durationMs: Date.now() - started });
    }
  } catch (error) {
    report({ phase: 'suite', status: 'failed', error: errorText(error) });
    process.exitCode = 1;
  } finally {
    try {
      if (browser) await browser.close();
    } finally {
      forwarder?.close();
      forwarder?.closeAllConnections();
      try {
        if (server) {
          const response = await fetch(server.shutdown_url, {
            method: 'POST',
            headers: { 'x-ui-token': server.token },
            signal: AbortSignal.timeout(TIMEOUT),
          });
          assert.equal(response.status, 200, 'UI server shutdown HTTP status');
          const { code, error } = await waitForExit(exited);
          if (error) throw error;
          assert.equal(code, 0, 'TetherPane exit code after shutdown');
          report({ phase: 'shutdown', status: 'passed', httpStatus: response.status, exitCode: code });
        }
      } catch (error) {
        report({ phase: 'shutdown', status: 'failed', error: errorText(error) });
        process.exitCode = 1;
      } finally {
        if (child?.pid && child.exitCode === null && child.signalCode === null) {
          child.kill();
          await waitForExit(exited);
        }
        await rm(cwd, { recursive: true, force: true, maxRetries: 3 });
      }
    }
  }
}

// capture_v2_showcase.js reuses these helpers without running the suite.
module.exports = {
  DESKTOP, MOBILE, DISCOVERY_TIMEOUT, REPO_ROOT, TIMEOUT, ARENA_PROMPT,
  loadPlaywright, uiServerEnv, waitForServer, waitForExit, monitorPage, ipc, waitForIpc, ideTargets, catalogModels,
  openPage, openAcp, openNode, setLanguage, setTheme, hudMetrics, topbarOverflow, openLabTab, arenaContestants,
  pickArenaPair, runArenaUi, isFakeModel,
};

if (require.main === module) {
  main().catch(error => {
    console.error(JSON.stringify({ phase: 'harness', status: 'failed', error: error.message }));
    process.exitCode = 1;
  });
}
