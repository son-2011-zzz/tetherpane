# Desktop E2E regressions

This Playwright suite runs headless Chromium against the real Windows debug build in `TetherPane.exe --ui-server` mode. It uses a fresh temporary data root and exercises the Rust IPC handlers with no UI mocks.

From the repository root, build the debug executable and install Playwright with Chromium if needed.

```powershell
cargo build -p tetherpane-desktop -j 2
npm install --no-save playwright
npx playwright install chromium
```

Run all thirteen regressions with an installed, authenticated CLI such as Antigravity CLI or Codex CLI. `reg_12` needs two reachable CLI models.

```powershell
node tests/e2e/regression_suite.js --port 19878 --artifacts-dir "C:\Temp\tetherpane-e2e"
```

Run the UI and IPC checks without making a live inference call. This skips `reg_07` and the live `arena.run` in `reg_12`.

```powershell
node tests/e2e/regression_suite.js --skip-live-cli
```

Pass `--port <port>` to use a fixed browser-facing loopback port. For builds that choose an ephemeral port, the harness forwards traffic to its spawned server. Pass `--url <url>` instead to use the descriptor URL (including its token) of an already running server with a fresh, disposable data root. The harness shuts down only its own spawned server. For an external server, set `TETHERPANE_BIND=127.0.0.1:0` and `TETHERPANE_DISCOVERY_ADDR=127.0.0.1:0` at startup to isolate the mobile HTTP and UDP discovery listeners.

Set `TETHERPANE_EXE` to use an existing build outside `target/debug`. Set `PLAYWRIGHT_PATH` to use an existing Playwright package directory. Add `--keep-artifacts` to save per-test screenshots in a temporary directory, or pass `--artifacts-dir <dir>` to choose where to save them. The suite prints a JSON result for each check and exits nonzero on failure.

`reg_08_multi_agent_model_switching` compares the node popover's model list with the live catalog for each installed, model-capable CLI. It checks for duplicate or invalid options and verifies that changing the dock model synchronizes the active step's agent and model.

For each future bug fix, add a named `reg_XX_*` function to `regression_suite.js` and register it in the `regressions` array. Drive the UI with Playwright and use real IPC replies when an assertion needs backend data.

## v2 regressions

Every v2 check fails on a console error, page error, native dialog, HTTP 5xx response, or a known fake model ID.

- `reg_09_live_hardware_telemetry_hud` compares the topbar `#tp-hud-pill` CPU, RAM, and commit values with `system.telemetry` and requires them to be non-zero. It opens `#tp-hud-drawer` and checks the GPU, every LAN IP, and the tracked AI process chips. It then checks that the topbar does not overflow horizontally at 1280x840, 980x660, and 640x700 in the Obsidian Aurora (dark) and Quartz Daylight (light) themes.
- `reg_10_cmdk_palette_and_keyboard_shortcuts` opens `#tp-cmdk-dialog` with `Control+K` and with `#tp-cmdk-btn`, checks filtering and the empty state, and switches to `lab` by pressing `Enter` on the palette command. It then opens `#tp-shortcuts-dialog` with `?` and closes it with `Escape`.
- `reg_11_lab_git_radar_and_chained_blueprints` compares `git.radar` for this checkout with `git rev-parse`. It then turns the isolated temporary workspace into a Git repository (branch `reg-11-radar`, with `Cargo.toml`, `package.json`, and a modified `README.md`) and checks that the Git Radar tab shows its branch, commits, Rust and Node.js stack, and dirty files. It loads the "Review Diff" pipeline into ACP, checks that `workflow.templates` returns four blueprints bound only to discovered models, and loads the first blueprint into ACP.
- `reg_12_multi_agent_arena_live_catalog_and_history` checks that the Arena contestant and judge lists contain only discovered, reachable models. Unless `--skip-live-cli` is passed, it races two contestants on `Reply with only 42`, preferring `agy_cli` `gemini-4-neon-low` and `codex` `gpt-6.2-sol`. It requires `42`, `duration_ms`, `tokens`, and `tokens_per_sec` greater than zero, and checks that the run persists in `arena.list`. Finally it checks that `arena.clear` empties the history.
- `reg_13_mobile_bridge_v2_auth_and_routes` enables sharing if needed and finds the live mobile HTTP listener from `share.invite` and `share.discovery.lan_address`. The harness lets the OS allocate loopback ports for both sharing listeners. All eight `/api/mobile/v2/*` routes must reject missing and invalid `X-Peer-Ticket` headers with 401 or 403. After pairing through `viewer.pair`, the five GET routes must return HTTP 200 JSON with real data, and `quick-action` must reject disallowed or missing actions with 400. The check revokes the paired device, confirms that the revoked ticket is rejected, and restores the sharing state.

## v2 showcase screenshots

`capture_v2_showcase.js` starts its own `TetherPane.exe --ui-server <descriptor>` with a temporary data root, using the repository as its working directory. It switches the UI to Vietnamese and saves five 1280x840 desktop screenshots and a 390x844 phone screenshot to `--out-dir`. It stops on any browser error and shuts down only its own server through `POST /__shutdown`.

```powershell
node tests/e2e/capture_v2_showcase.js --exe target\debug\TetherPane.exe --out-dir "C:\Temp\tetherpane-v2-showcase"
```

| File | Content |
| --- | --- |
| `v2_showcase_acp_obsidian_vi.png` | ACP in Obsidian Aurora with the HUD pill, the graph, and `#node-popover` |
| `v2_showcase_hud_cmdk_vi.png` | `#tp-hud-drawer` with `#tp-cmdk-dialog` open |
| `v2_showcase_arena_live_vi.png` | A live two-model Arena run returning 42 with time, tokens, and tok/s |
| `v2_showcase_git_radar_vi.png` | Git Radar with the repository branch, commits, tech stack, and diff controls |
| `v2_showcase_light_quartz_vi.png` | Connect in Quartz Daylight with the installed IDEs and the HUD pill |
| `v2_showcase_mobile_390x844_vi.png` | Arena on a 390x844 touch viewport in Obsidian Aurora with the HUD pill and zero horizontal overflow |

Live CLI execution is the default and can be selected explicitly with `--live-cli`. It needs two reachable CLI models. Both contestants must reply with exactly `42` and report positive duration, token count, and speed. The script checks the winning card and its Vietnamese badge before capture. It reports a warning if the judge omits a winner and the backend selects the fastest successful contestant.

Pass `--quick` or `--skip-live-cli` to capture the idle Arena as `v2_showcase_arena_smoke_vi.png` along with the other five screenshots.
