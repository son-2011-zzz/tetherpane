# TetherPane build and QA log

## 2026-11-29

- Wave 1 merged the Android client and APK CI (`30b7fd1`), Python voice and MCP bridge (`b3d9bfd`), Rust host/relay and protocol (`4cdca58`), web portal and design system (`11f0c09`), and the Android voice/chat and stream usability work (`5baeaf4`).
- Wave 2A merged the TetherPane web and design rebrand (`560a51b`) and Rust, Python, and Android rebrand (`0022b8c`). The source audit used the repository and its Git history. The reference screenshot directory contains only its tracked placeholder. The four QA screenshots are from TetherPane's own local portal.
- Wave 2 preflight added Playwright 1.65.1 and axe-core, reused cached Chromium revision 1255, and covered 11 routes plus four user flows on each viewport. The Rust/Python smoke runs three processes on ephemeral loopback ports and exercises signed pairing, stream negotiation, topology rollback, relay revocation, voice and MCP.
- QA corrected keyboard access and control contrast, Free-tier error handling, post-deletion navigation, insecure development auth and billing defaults, and ticket/relay interoperability. The findings and remaining production issues are in [bugs.md](bugs.md).
- Final commands passed with 17 Rust tests, 18 Python tests, 11 Vitest tests, 30 Playwright tests, 7 live smoke checks, and 28/28 static generation steps in the production web build. The staged source passed the brand sweep after Rust artifact cleanup.
- The audited feature score is 60.2/100 with zero matrix problems and 4 of 23 must-haves verified as complete. Native playback, Android APK execution, deployed services, and hardware/provider checks remain release work.
