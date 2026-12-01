'use strict';

const assert = require('node:assert/strict');
const { execFileSync, spawn } = require('node:child_process');
const { existsSync, readFileSync, statSync } = require('node:fs');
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
  await openPage(page, 'connect');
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
  await openAcp(page);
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
  for (const viewport of [DESKTOP, { width: 980, height: 660 }, { width: 640, height: 700 }]) {
    await page.setViewportSize(viewport);
    await openAcp(page);
    const rail = page.locator('aside.rail');
    assert(await rail.isVisible(), `ACP rail hidden at ${viewport.width}×${viewport.height}`);
    assert.notEqual(await rail.evaluate(el => getComputedStyle(el).display), 'none');
    for (const name of ['connect', 'chat', 'acp', 'assistant', 'appearance']) {
      assert(await nav(page, name).isVisible(), `ACP nav button ${name} hidden at ${viewport.width}px`);
    }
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

const regressions = [
  reg_01_strict_installed_ides_only,
  reg_02_zero_hardcoded_fake_models_and_no_fake_vision_buttons,
  reg_03_acp_persistent_rail_and_single_row_toolbar,
  reg_04_acp_unscaled_popover_and_agent_model_filtering,
  reg_05_in_place_workflow_save_and_no_native_dialogs,
  reg_06_seven_languages_clean_rendering,
  reg_07_real_live_cli_execution_no_echo,
  reg_08_multi_agent_model_switching,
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
    env: { ...process.env, OPENAI_API_KEY: '', ANTHROPIC_API_KEY: '', GEMINI_API_KEY: '', GOOGLE_API_KEY: '' },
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

main().catch(error => {
  console.error(JSON.stringify({ phase: 'harness', status: 'failed', error: error.message }));
  process.exitCode = 1;
});
