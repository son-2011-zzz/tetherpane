# Entrepreneur Research & Fix Plan (`/replica-entrepreneur`)

Sample size: **238** real verbatim public reviews/comments across **3 sources** (`hacker-news`: 121, `app-store`: 97, `github-issues`: 20). 97 had star ratings. See [reviews.csv](file:///C:/Users/saoma/Desktop/dani-clone/replica/reviews.csv) and [feedback.md](file:///C:/Users/saoma/Desktop/dani-clone/replica/feedback.md).

## 1. What they hate

1. **Bugs, launch crashes, and broken display-recovery updates** (40 reviews across 3 sources + 9 update-regression reviews across 3 sources).
   - `"Latest update causes the all to crash right away on launch."` (`app-store`, 1*) https://itunes.apple.com/us/review?id=1581225015&type=Purple%20Software
   - ``"A missing or stale `reg_recovery` in that map could erase or replace the host's display recovery record."`` (`github-issues`) https://github.com/rustdesk/rustdesk/pull/17278
2. **Pricing shenanigans & subscription frustration** (12 reviews across 2 sources).
   - `"I dropped TeamViewer after their security and pricing shenanigans, and switched over to AnyDesk."` (`hacker-news`) https://news.ycombinator.com/item?id=24976010
   - `"A low membership price puts it in the range of people who just want access to the tools."` (`hacker-news`) https://news.ycombinator.com/item?id=32199103
3. **Cursor/encoding latency, blurry IDE text, and mobile battery heat** (12 reviews across 2 sources).
   - `"This is about how quickly your mouse cursor moves in response to mouse movements and that latency needs to be 16ms or less."` (`hacker-news`) https://news.ycombinator.com/item?id=33118026
   - `"Parsec's latency is great, but it's not great for text (like to the point I can barely read text in VSCode). Are my settings off, or is this an acceptable tradeoff for the heavy graphics workloads they are targeting?"` (`hacker-news`) https://news.ycombinator.com/item?id=28136538
4. **Cloud voice/data privacy worries** (6 reviews across 2 sources).
   - `"The privacy angle was a big reason I went local from the start — I didn't want my voice being sent to anyone's server."` (`hacker-news`) https://news.ycombinator.com/item?id=47628342
   - `"It’s privacy-first, fully local, and designed for developers/self-hosters who want real automation instead of just advice."` (`hacker-news`) https://news.ycombinator.com/item?id=47044987
5. **Broken non-ASCII/mobile keyboard input & sync losses** (3+ reviews across 3 sources; surfaced in hand-read 1* list).
   - `"操作windows系统，ios输入不了文字 请修复. 操作windows系统，ios输入不了文字"` (`app-store`, 1*) https://itunes.apple.com/us/review?id=1581225015&type=Purple%20Software

## 2. What is missing

1. **Reliable mobile & virtual display continuity across Windows + Android** (69 reviews across 3 sources).
   - `"Since android 10 and its desktop mode would be nice to have virtual displays there as well."` (`hacker-news`) https://news.ycombinator.com/item?id=25897388
   - `"Essentially you need to "hand off" a session started from your computer to the mobile app."` (`hacker-news`) https://news.ycombinator.com/item?id=48723925
2. **Custom resolution/DPI presets & hardware cursor responsiveness without manual driver compilation** (17 reviews across 3 sources).
   - `"[Bug]: Can't change to custom resolution: ### Which OS?"` (`github-issues`) https://github.com/VirtualDrivers/Virtual-Display-Driver/issues/407
   - `"...ource virtual display driver for Windows, but there are a lot of "code samples" out there that work, you just need to go through the painful process of compiling and installing them...."` (`hacker-news`) https://news.ycombinator.com/item?id=34011820
3. **Actionable voice-to-agent handoff with readable context (not unheard audio blobs)** (14 reviews across 3 sources).
   - `"Quite often the voice notes remain unheard for hours, due to the call to action (the notification) not letting me see what I need to react to, or if I'm in meetings and cannot listen for a period of time."` (`hacker-news`) https://news.ycombinator.com/item?id=34051357

## 3. What is unsolved

1. **Developers & remote power users who want crisp text + <16ms remote display + local voice/MCP automation without enterprise TeamViewer pricing or fragile DIY Tailscale+SSH+Whisper scripts.**
   - Current tools force a split: gaming streamers blur VSCode text (4:2:0 chroma), enterprise remote tools charge steep per-seat pricing, virtual display drivers require manual setup, and voice tools send audio to third-party clouds or dump silent audio notes without a visual action card.
2. **Thin themes noted honestly (not treated as broad trends):** Notifications/spam (5 reviews, 1 source), Ads (2 reviews), Support response time (1 review).

## 4. Fix plan (prioritized differentiators added to `features.csv` as `original=no`)

| # | Fix to build | Size | Skill / Owner | Evidence |
| --- | --- | --- | --- | --- |
| 1 | **Text-Sharp 4:4:4 Preset & Adaptive Bitrate Toggle** right on the mobile quick drawer (`S10`) plus latency/FPS HUD telemetry badge (`S09`) | S | `/replica-build` | Performance (12 reviews) + Parsec blurry VSCode text complaint |
| 2 | **Signed Safe-Mode Display Recovery & Rollback Guard** (restores physical monitor topology cleanly on crash/disconnect; never strands host display state) | S | `/replica-build` (Host) | Bugs/crashes (40 reviews) + `reg_recovery` GitHub PR |
| 3 | **One-Click Virtual Display Resolution & DPI Presets** (`1080p`, `1440p`, `4K`, portrait tablet) without compiling drivers manually | S | `/replica-build` (Host + Android) | Customisation (17 reviews) + Virtual-Display-Driver issues |
| 4 | **Always-Visible Actionable Transcript Cards on Voice & Chat** (every voice command renders instant local transcript + action summary alongside TTS audio for meetings) | S | `/replica-build` (Bridge + Web/Android) | Notifications/voice notes quote (`hn.algolia` 34051357) |
| 5 | **Transparent One-Click Cancel & Instant GDPR Account Wipe** plus strict local-only free LAN mode requiring zero account | S | `/replica-backend` + `/replica-launch` | Price/paywalls (12 reviews) + Privacy (6 reviews) |
| 6 | **Unicode/IME Input Safe Bridge** (`text` UTF-8 fallback when raw virtual-key mapping differs across keyboard locales) | S | `/replica-build` (Host + Android) | App Store 1* non-ASCII input & HN locale keyboard issues |

## 5. Positioning angle options

1. **Option A (Recommended — Developer & Power-User Remote + Local AI Companion):**
   - For **Windows developers and power users** who **hate blurry text in remote desktops, fragile Tailscale+Whisper hacks, and cloud voice tools that upload audio**, **our app** **streams crisp <16ms remote & virtual displays with 100% local voice/MCP agent control from your Android phone**.
   - Evidence: Bugs/crashes (40 reviews across 3 sources), Platforms/mobile (69 reviews across 3 sources), Performance/latency (12 reviews), Privacy/local voice (6 reviews).
2. **Option B (Anti-Subscription-Blocker Utility):**
   - For **solo builders tired of TeamViewer/RustDesk commercial licensing surprises**, **our app** **keeps full local LAN remote desktop, virtual display, and offline AI voice free forever with transparent flat-rate 4G/5G relay tiers**.
   - Evidence: Price/paywalls (12 reviews across 2 sources).
3. **Option C (Tablet-as-Monitor + Agent Workspace):**
   - For **laptop users wanting a zero-driver-hassle Android second screen**, **our app** **turns any Android phone or tablet into a crisp HiDPI extended monitor with 1-click DPI presets and touch/stylus control**.
   - Evidence: Platforms/mobile (69 reviews across 3 sources), Customisation/presets (17 reviews across 3 sources).
