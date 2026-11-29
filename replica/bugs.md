# TetherPane QA findings

Review date 2026-11-29. The local integration suite has zero open S1/S2 defects. Production launch still has two S2 blockers.

| ID | Severity | Status | Finding and verification |
| --- | --- | --- | --- |
| QA-01 | S2 | Closed | A Free-tier host-cap check returned 500 through Next.js because separately bundled routes held different copies of the store error class. The browser flow now verifies HTTP 403 for the second host and for Free relay access. |
| QA-02 | S2 | Closed | Account deletion could complete while the mobile browser stayed on settings. A full navigation follows deletion. Desktop and mobile verify the cleared cookie, rejected overview and sign-in, and an empty replacement account. The API suite verifies wipe counts. |
| QA-03 | S2 | Closed | Pricing, invoice, and legal tables were unreachable by keyboard when they scrolled. Their named focusable regions pass axe on both viewports. |
| QA-04 | S2 | Closed | Design primitives had inaccessible loading labels, an unnamed chroma switch, and low-contrast dimmed text. The rendered design route passes axe on both viewports. |
| QA-05 | S2 | Closed | Relay kill could terminate a peer before its close frame, and the relay did not accept the portal's session ID array. The live smoke verifies the signed batch request, both close frames, and HTTP 403 reconnect rejection. |
| QA-06 | S2 | Closed | Portal relay tickets did not match the Rust claim and signature format. Client and host tickets now carry separate roles and numeric priority. Host entitlement responses expose a native-compatible compact ticket. Verified by API tests and the native ticket/loopback suites. |
| QA-07 | S2 | Closed | Host synthetic mode could still use OS input, and JPEG video could be announced as H.264. Synthetic runs now dry-run input and the Host negotiates its implemented MJPEG codec. The Rust stream integration and three-process smoke pass. |
| QA-08 | S1 | Closed in source | Host LAN mode allowed unauthenticated administration. Management now requires loopback with a local Host and same-origin browser requests. Paired peers require a valid ticket for remote controls and can revoke their own device. Host integration and loopback smoke verify the supported paths. |
| QA-09 | S1 | Closed in source | Sandbox auth and billing could run in production. Production requires configured secrets, demo authentication stays in development, and unverified Android receipts cannot activate a paid tier in production. Local email auth, billing sandbox, and deletion regression tests pass. |
| REL-01 | S2 | Open for production | The PostgreSQL adapter still inherits in-memory account/device/subscription writes. Local deletion clears the memory copy and the SQL path now also clears that snapshot. Durable multi-instance account and billing lifecycle verification requires a complete adapter and a disposable production-like database. |
| REL-02 | S2 | Open for production | The relay server, signed tickets, and simulated peers pass over loopback. The Windows daemon still needs a tested production host attachment path before a physical Android client can verify real 4G/5G streaming. |

The feature matrix records remaining capabilities and verification gaps for Android APKs, hardware encoding and multi-monitor behavior, Google OAuth and Play billing, transactional email, and live neural voice.
