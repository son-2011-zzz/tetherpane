# Desktop E2E regressions

This Playwright suite runs headless Chromium against the real Windows debug build in `TetherPane.exe --ui-server` mode. It uses a fresh temporary data root and exercises the Rust IPC handlers with no UI mocks.

From the repository root, build the debug executable and install Playwright with Chromium if needed.

```powershell
cargo build -p tetherpane-desktop -j 2
npm install --no-save playwright
npx playwright install chromium
```

Run all eight regressions with an installed, authenticated CLI such as Antigravity CLI or Codex CLI.

```powershell
node tests/e2e/regression_suite.js --port 19878 --artifacts-dir "C:\Temp\tetherpane-e2e"
```

Run the seven UI and IPC checks without making a live inference call.

```powershell
node tests/e2e/regression_suite.js --skip-live-cli
```

Pass `--port <port>` to use a fixed browser-facing loopback port. For builds that choose an ephemeral port, the harness forwards traffic to its spawned server. Pass `--url <url>` instead to use the descriptor URL (including its token) of an already running server with a fresh, disposable data root. The harness shuts down only its own spawned server.

Set `TETHERPANE_EXE` to use an existing build outside `target/debug`. Set `PLAYWRIGHT_PATH` to use an existing Playwright package directory. Add `--keep-artifacts` to save per-test screenshots in a temporary directory, or pass `--artifacts-dir <dir>` to choose where to save them. The suite prints a JSON result for each check and exits nonzero on failure.

`reg_08_multi_agent_model_switching` compares the node popover's model list with the live catalog for each installed, model-capable CLI. It checks for duplicate or invalid options and verifies that changing the dock model synchronizes the active step's agent and model.

For each future bug fix, add a named `reg_XX_*` function to `regression_suite.js` and register it in the `regressions` array. Drive the UI with Playwright and use real IPC replies when an assertion needs backend data.
