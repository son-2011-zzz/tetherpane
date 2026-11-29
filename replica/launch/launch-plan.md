# Launch Plan: TetherPane (`/replica-launch`)

## Pre-Launch Checklist
1. **Waitlist / Closed Beta:** Enable beta signup form on `/signup` + Android Google Play Closed Testing track (`app-release.aab`).
2. **Telemetry & Error Tracking:** Privacy-friendly analytics (Plausible/Vercel Analytics without invasive cookies) + Sentry (PII scrubbing enabled).
3. **Distribution Channels (no spam, lead with concrete fixes):**
   - **Hacker News (`Show HN`):** Lead with technical deep-dive on Rust DXGI + sub-16ms input + 4:4:4 text mode + local-first Ed25519 voice/MCP without cloud audio uploads.
   - **Reddit (`r/selfhosted`, `r/cloudygamer`, `r/ClaudeCode`, `r/LocalLLaMA`):** Share real latency benchmarks and zero-cloud-audio architecture rather than generic promo copy.
   - **Product Hunt:** Launch video showing Android 320ms window drag, Virtual Extended Display spin-up, Privacy Curtain, and hands-free IDE MCP trigger.
4. **First 10 Manual Beta Users:**
   - 4 Windows developers who use Android tablets as second monitors (validate 4:4:4 text & DPI presets).
   - 3 Claude Code / Codex / Cursor users testing hands-free local voice + 13-tool MCP automation.
   - 3 multi-PC power users testing 4-edge KVM + 4G/5G E2EE relay failover & Device Lock revocation.
5. **Play Store Review Notes Prep:**
   - Supply demo test account email + mock/staging host walkthrough video, Data Safety declaration (zero audio/screen retention on cloud), and link to live `/privacy` & `/terms`.
