# Desktop E2E regressions

This Playwright suite runs headless Chromium against the real Windows debug build in `TetherPane.exe --ui-server` mode. It uses a fresh temporary data root and exercises the Rust IPC handlers with no UI mocks.

From the repository root, build the debug executable and install Playwright with Chromium if needed.

```powershell
cargo build -p tetherpane-desktop --bin TetherPane
npm install --no-save playwright
npx playwright install chromium
```

Run all seven regressions with an installed, authenticated CLI such as Antigravity CLI or Codex CLI.

```powershell
node tests/e2e/regression_suite.js
```

Run the six offline UI and IPC checks without making a live CLI call.

```powershell
node tests/e2e/regression_suite.js --skip-live-cli
```

Set `TETHERPANE_EXE` to use an existing build outside `target/debug`. Set `PLAYWRIGHT_PATH` to use an existing Playwright package directory. Add `--keep-artifacts` to save per-test screenshots in a temporary directory, or pass `--artifacts-dir <dir>` to choose where to save them. The suite prints a JSON result for each check and exits nonzero on failure.

For each future bug fix, add a named `reg_XX_*` function to `regression_suite.js` and register it in the `regressions` array. Drive the UI with Playwright and use real IPC replies when an assertion needs backend data.
