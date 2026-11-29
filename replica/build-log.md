# TetherPane build and QA log

## 2026-11-29 — Wave 2 and earlier

- Wave 1 merged the Android client and APK CI (`30b7fd1`), Python voice and MCP bridge (`b3d9bfd`), Rust host/relay and protocol (`4cdca58`), web portal and design system (`11f0c09`), and the Android voice/chat and stream usability work (`5baeaf4`).
- Wave 2A merged the TetherPane web and design rebrand (`560a51b`) and Rust, Python, and Android rebrand (`0022b8c`). The source audit used the repository and its Git history. The reference screenshot directory contains only its tracked placeholder. The four QA screenshots are from TetherPane's own local portal.
- Wave 2 preflight added Playwright 1.65.1 and axe-core, reused cached Chromium revision 1255, and covered 11 routes plus four user flows on each viewport. The Rust/Python smoke runs three processes on ephemeral loopback ports and exercises signed pairing, stream negotiation, topology rollback, relay revocation, voice and MCP.
- QA corrected keyboard access and control contrast, Free-tier error handling, post-deletion navigation, insecure development auth and billing defaults, and ticket/relay interoperability. The findings and remaining production issues are in [bugs.md](bugs.md).
- Final commands passed with 17 Rust tests, 18 Python tests, 11 Vitest tests, 30 Playwright tests, 7 live smoke checks, and 28/28 static generation steps in the production web build. The staged source passed the brand sweep after Rust artifact cleanup.
- The audited feature score is 60.2/100 with zero matrix problems and 4 of 23 must-haves verified as complete. Native playback, Android APK execution, deployed services, and hardware/provider checks remain release work.

## 2026-11-29 — Wave 3

- `w7a` (`6c3045b`) merged the Drizzle PostgreSQL store and migration. The PGlite suite applies the base schema and migration and exercises credential persistence, concurrent host caps, webhook deduplication and rollback, revocation, entitlement rotation, tenant isolation, and GDPR cascades. The runtime npm audit reported 0 vulnerabilities.
- `w7b` (`f4e6a6a`) merged the Windows Host's outbound Relay attachment and UDP discovery responder. The smoke harness completed 8/8 checks on its first run, including encrypted Host ↔ Relay ↔ client streaming, signed session kill with Host topology rollback, and a UDP reply from the live Host. Signed Relay close delivery failed in 1 of 8 smoke repeats and 3 of 12 Host integration suite repeats.
- `w7c` refreshed [QA findings](bugs.md), the [test plan](test-plan.md), and [deploy preflight](deploy.md) against the merged code. Vitest passed 21 tests, including 10 with PGlite. Rust passed 20 tests with 0 warnings on rerun, Python passed 18 tests, and the Next.js build completed 27/27 static generation steps. Playwright passed 29/30 in the full run and 7/8 in focused preview repeats. The [parity report](parity.md) scores 62.6/100 across 44 features, with 5 of 23 must-haves complete and 0 matrix problems. Physical Android and Windows hardware, deployed services, and live owner accounts remain release gates.
