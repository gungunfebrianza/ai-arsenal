<div align="center">

<img src="docs/assets/hero-banner.gif" alt="AI Arsenal — Animated Native macOS Menu Bar & Windows System Tray HUD" width="100%" />

<br />

[![CI](https://github.com/gungunfebrianza/ai-arsenal/actions/workflows/ci.yml/badge.svg)](https://github.com/gungunfebrianza/ai-arsenal/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-F59E0B?style=flat-square)](LICENSE)
![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-Native%20Core-F74C00?style=flat-square&logo=rust&logoColor=white)
![React 19](https://img.shields.io/badge/React-19%20%2B%20TS-61DAFB?style=flat-square&logo=react&logoColor=black)
![macOS](https://img.shields.io/badge/macOS-12%2B%20Apple%20Silicon%20%2F%20Intel-000000?style=flat-square&logo=apple&logoColor=white)
![Windows 11](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=flat-square&logo=windows&logoColor=white)
![macOS App](https://img.shields.io/badge/macOS%20App-5.7%20MB-10B981?style=flat-square)
![Tests](https://img.shields.io/badge/Tests-34%20Passing-10B981?style=flat-square)
![Audit](https://img.shields.io/badge/npm%20audit-0%20vulnerabilities-10B981?style=flat-square)

**A razor-sharp, native macOS menu bar & Windows system tray mission-control HUD for live AI quotas — Antigravity, OpenAI Codex, Claude Code, and every custom AI credit pool in your stack.**

[Motion Preview](#-live-motion-preview) · [4 Themes](#-four-crafted-themes) · [UI Gallery](#-feature-gallery) · [Capabilities](#-key-features) · [Engineering](#-performance--data-integrity) · [Quick Start](#-quick-start)

</div>

---

## ⚡ Live Motion Preview

<table>
  <tr>
    <td align="center" width="440">
      <img src="docs/assets/ai-arsenal-motion.gif" alt="AI Arsenal live motion preview: Bento HUD, Reset Horizon hover, Claude 7-Day Activity inspector, Plasma Slidebar crimson warning drag, Settings Studio CLI diagnostics, acoustic visualizer, and 4-theme morph" width="420" />
    </td>
    <td valign="middle">
      <h3>Real Interactive Capture — Every Pixel Live</h3>
      <p><strong>1. Zero-Scroll Bento HUD &amp; Reset Horizon</strong><br />
      Glance at Antigravity, Codex, and Claude together, then glide across the logarithmic <code>Now → 5h → 24h → 7d</code> Reset Horizon dots for exact local reset clocks.</p>
      <p><strong>2. Claude Code 7-Day Activity Inspector</strong><br />
      Focus Claude via Arsenal Pulse (or press <code>3</code>), inspect daily token &amp; turn peaks on hover, and spot crimson early-depletion forecasts instantly.</p>
      <p><strong>3. 24-Cell Plasma Slidebar</strong><br />
      Scrub custom pools smoothly with magnetic 25% ticks, a floating real-time delta pill, hover-revealed glass action capsules, and pulsing crimson <code>&lt;20%</code> alerts.</p>
      <p><strong>4. Settings Studio &amp; 4-Theme Morph</strong><br />
      Inspect live detected CLI paths (<code>~/.local/bin/agy</code>, <code>codex</code>, <code>~/.claude</code>), preview tones with the 7-bar acoustic visualizer, and switch instantly between <strong>Obsidian</strong>, <strong>Midnight</strong>, <strong>Frosted Glass</strong>, and <strong>Light</strong>.</p>
    </td>
  </tr>
</table>

---

## 🎨 Four Crafted Themes

### Obsidian · Midnight · Frosted Glass · Light *(+ System Auto)*

<div align="center">
  <img src="docs/assets/screen-themes-trio.png" alt="AI Arsenal themes: Obsidian, Midnight, Frosted Glass, and Light" width="100%" />
</div>

---

## 📸 Feature Gallery

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/assets/screen-live-quota.png" alt="Bento HUD, Tactical Agent Advisor, and Reset Horizon" width="100%" />
      <br />
      <strong>Bento HUD · Tactical Advisor · Reset Horizon</strong>
      <br />
      <sub>3-provider radial Pulse strip, live optimal-routing pill, logarithmic reset timeline, paired 5h/weekly Bento cards &amp; predictive sparklines.</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/assets/screen-claude-activity.png" alt="Claude Code 7-Day Activity Inspector & Early-Depletion Forecast" width="100%" />
      <br />
      <strong>Claude Code + 7-Day Inspector &amp; Depletion Forecast</strong>
      <br />
      <sub>Deduplicated 5h/7d token telemetry, interactive daily spark-bars, context window %, and crimson dashed trajectory when burn rate outpaces reset.</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/assets/screen-manual-slidebar.png" alt="My Arsenal Plasma Slidebar with Pool Summary & Hover Action Capsule" width="100%" />
      <br />
      <strong>My Arsenal — 24-Cell Plasma Slidebar</strong>
      <br />
      <sub>Prepaid USD &amp; low-balance summary strip, grip-handle drag-and-drop reorder, hover glass action capsules, tinted status pills &amp; crimson &lt;20% pulse.</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/assets/screen-settings-studio.png" alt="Segmented Settings Studio & Live CLI Diagnostics" width="100%" />
      <br />
      <strong>Settings Studio &amp; Live CLI Diagnostics</strong>
      <br />
      <sub>3 zero-scroll sub-tabs, auto-detected CLI paths (<code>agy</code>, <code>codex</code>, <code>~/.claude</code>) with 1-click Re-scan, Claude statusline bridge &amp; JSON backups.</sub>
    </td>
  </tr>
</table>

---

## ✨ Key Features

### 1. Live Multi-Provider Telemetry & Mission Control (Official Interfaces Only)

| Provider | Data Source | What It Tracks | Refresh Strategy |
| :--- | :--- | :--- | :--- |
| **Google Antigravity** | Official `agy usage --json` CLI (auto-discovered on macOS & Windows) | **Gemini Models** (5h & weekly) + **Partner Models via Antigravity** (5h & weekly), reset countdowns, burn rate & predictive sparklines | Concurrent background poll (30s–10m) |
| **OpenAI Codex** | Persistent official `codex app-server --stdio` JSON-RPC (`account/rateLimits/read`) | ChatGPT plan tier, **5-hour** & **weekly** remaining %, reset countdowns, credits, access & stderr diagnostics | Persistent background stdout/stderr reader (`<50ms` reads, clean `Drop` shutdown) |
| **Claude Code** | Incremental `~/.claude/projects/**/*.jsonl` scanner (`d_type` pre-filtered) + PID-safe `statusline-toolkit` plugin | Deduplicated **5h & 7d** tokens/turns, interactive **7-Day Activity Bars**, active model, context %, session cost & exact **Anthropic 5h/7d %** quota | Incremental byte-offset cache + zero-polling native **FSEvents / OS file watcher** (`<200ms`) |

- **Zero-Scroll Bento / Detailed HUD Toggle**: Pair `5h` and `Weekly` buckets side-by-side in Bento mode or expand to full 20-segment Detailed cards with one click.
- **Tactical Agent Advisor**: Live routing pill highlighting unused expiring weekly quota (**`BURN FIRST`**), hot burn rates (**`SWITCH TO`**), or strongest healthy reserve (**`OPTIMAL`**).
- **Reset Horizon Timeline**: Logarithmic `Now → 5h → 24h → 7d` visual radar with pulsing amber urgency dots and instant local-time hover readouts.
- **Predictive Sparklines**: Auto-scaled trend lines with dashed forward trajectory projections and **`DEPLETES EARLY`** warnings when current burn pace will hit `0%` before reset.

### 2. Unique 24-Cell Plasma Slidebar (`My Arsenal`)
Track **Cursor Pro**, **OpenRouter Credits**, **Midjourney GPU Minutes**, **DeepSeek API**, **Perplexity**, or any custom AI pool (`%`, `Credits`, `USD ($)`, or `Requests`):
- **Tactile Energy Rail**: 24 illuminated LED cells with magnetic 25% milestone snaps (hold `Shift` for free precision) and `180ms` debounced MacBook trackpad commits.
- **Floating Telemetry Pill**: Tracks the thumb while dragging with live value + real-time delta (`-120 req`, `+$4.50`), edge-clamped so it never clips.
- **Adaptive Health Glow**: Preserves your service's brand accent normally, then switches to a pulsing crimson warning glow below `20%`.
- **Clean Card Ergonomics**: Live prepaid USD + low-balance pool summary strip, grip-handle drag-and-drop reordering, hover-revealed glass action capsules (`↺ ✎ 🗑`), quick `-10% / - / + / +10%` chips, click-to-type exact value, and instant **Refill/Reset** shimmer.

### 3. Native macOS Menu Bar & Windows System Tray Craft
- **5 Built-In Themes**: **Obsidian**, **Midnight**, **Frosted Glass** (macOS translucency + specular rim), **Light**, and **System**.
- **Dynamic 64×64 High-DPI Tray / Menu Bar Icon**: Pure Rust anti-aliased RGBA radial ring with bold `5×7` percentage digits — emerald (`≥50%`), amber (`20–49%`), crimson (`<20%`), memoized to skip redundant redraws.
- **Native Rounded Flyout & Mixed-DPI Multi-Monitor**: Dock-hidden `ActivationPolicy::Accessory` popover visible across all macOS Spaces (Retina 2× + 1× display aware, native `⌘C/⌘V/⌘X/⌘A/⌘Z` Edit menu routing), and hardware-accelerated Windows 11 `DWMWCP_ROUND` corners on Windows.
- **Audio & Reset Reminders**: Zero-dependency synthesized `Chime` / `Ping` / `Radar` PCM16 audio + OS system sounds (`afplay -v` on macOS, `winmm` on Windows) with a 7-bar acoustic visualizer, low-quota alerts, and 24h / 12h / hourly unused-quota reset reminders.

---

## 🛡 Performance & Data Integrity

| Engineering Layer | How AI Arsenal Stays Fast & Bulletproof |
| :--- | :--- |
| **Zero Idle Wakeups** | Native macOS **FSEvents** / Windows `ReadDirectoryChangesW` watcher replaces 1s polling; `arsenal://visibility` pauses the WKWebView clock deterministically when hidden (`0` ticks on `--minimized` login launch) |
| **Leaf-Node Render Isolation** | `useSyncExternalStore` with 1s `CountdownText` leaves + 60s `useMinuteClockMs` for cards/timelines + memoized tray PNG rendering |
| **Crash-Safe APFS / NTFS Storage** | Unique temp staging + `sync_all()` before atomic rename, rolling atomic `.bak` snapshots, corrupt-file quarantine (`*.corrupt.<ts>.json`) with auto-recovery |
| **Race-Free Concurrency** | Async `write_lock` serialization off-lock via `spawn_blocking`, commit-after-save ordering, rollback-safe backup imports, monotonic payload `revision` & `AtomicU64` history sequence guards |
| **Featherweight Native Bundle** | ThinLTO + `codegen-units = 1` + symbol stripping → **`5.7 MB` Apple Silicon `.app`** |

---

## 🏗 Architecture

```mermaid
flowchart LR
    subgraph Sources["Official Local Sources"]
        AGY["agy usage --json<br/>(Antigravity CLI)"]
        CDX["codex app-server --stdio<br/>(Persistent JSON-RPC)"]
        CLD["~/.claude/projects/*.jsonl<br/>+ PID-Safe Statusline Bridge"]
    end

    subgraph Rust["Rust Native Core (src-tauri)"]
        PROV["UsageProvider Trait<br/>(Cached CLI Discovery + Poller)"]
        WATCH["Native FSEvents Watcher<br/>+ Wake-from-Sleep Sync"]
        STORE["Crash-Safe Atomic Storage<br/>(sync_all + .bak Recovery + Burn Rate)"]
        TRAY["Memoized 64×64 RGBA Tray<br/>+ Accessory Menu Bar / Win11 DWM"]
        ALERT["Threshold &amp; Reset Reminders<br/>+ PCM16 Audio (afplay / winmm)"]
    end

    subgraph UI["React 19 + TypeScript Flyout"]
        PULSE["Arsenal Pulse, Tactical Advisor<br/>&amp; Reset Horizon Radar"]
        BENTO["Bento / Detailed Quota Cards<br/>&amp; Predictive Sparklines"]
        SLIDE["My Arsenal Plasma Slidebar<br/>&amp; Segmented Settings Studio"]
    end

    AGY --> PROV
    CDX --> PROV
    CLD --> PROV
    CLD --> WATCH
    WATCH --> PROV
    PROV --> STORE
    PROV --> TRAY
    PROV --> ALERT
    PROV -- "Monotonic Revision IPC" --> UI
    STORE <--> UI
```

---

## ⌨️ Controls & Shortcuts

| Action | Shortcut / Interaction |
| :--- | :--- |
| Toggle AI Arsenal from anywhere | `Ctrl + Shift + A` (`⌃⇧A` on macOS, customizable in Settings) |
| Switch tabs (`Live Quota` / `My Arsenal` / `Settings`) | `⌘1` / `⌘2` / `⌘3` or `⌘,` (`Ctrl+1/2/3` on Windows) |
| Refresh now / Pin flyout open | `⌘R` / `⌘P` (`Ctrl+R` / `Ctrl+P` on Windows) |
| Focus Antigravity / Codex / Claude / All | `1` / `2` / `3` / `0` on Live Quota (or click Pulse ring) |
| Close drawer or hide to menu bar / tray | `Esc` |
| Free-precision slidebar drag (bypass 25% snaps) | Hold `Shift` while dragging |
| Fine-tune slidebar via trackpad / scroll wheel | Click/focus rail (or hold `Shift`/`Alt`) + scroll |
| Keyboard scrub on slidebar | `←` / `→` (`Shift` for 5×), `Home` (0%), `End` (100%) |
| Type exact numeric value | Click the numeric readout under any slidebar |

---

## 🚀 Quick Start

### Prerequisites
- **macOS 12+** (Apple Silicon or Intel, Xcode Command Line Tools) **or** **Windows 10 / 11** (WebView2 runtime)
- **Node.js 20+** and **Rust / Cargo**
- Optional live providers (AI Arsenal works with any subset you have installed):
  - **Antigravity CLI**: `agy login` (verify with `agy usage --json`)
  - **OpenAI Codex CLI**: `codex login`
  - **Claude Code**: Run Claude Code locally; optionally enable the 1-click non-invasive `statusline-toolkit` plugin in **Settings → CLIs & Data**

### Run & Build

```bash
# 1. Clone and install frontend dependencies
git clone https://github.com/gungunfebrianza/ai-arsenal.git
cd ai-arsenal
npm install

# 2. Run in hot-reload development mode
npm run tauri:dev

# 3a. Build native macOS .app bundle (~5.7 MB, Apple Silicon / Intel)
npx tauri build --bundles app
open "src-tauri/target/release/bundle/macos/AI Arsenal.app"

# Optional: install to /Applications on macOS
cp -R "src-tauri/target/release/bundle/macos/AI Arsenal.app" /Applications/

# 3b. Build standalone Windows executable
npx tauri build --no-bundle
./src-tauri/target/release/ai-arsenal.exe &
```

### Testing

```bash
# Frontend unit tests (Vitest)
npm test

# Offline Rust unit tests (CI-safe, 0.03s)
cd src-tauri && cargo test --lib

# Live provider integration tests (requires local agy/codex/claude)
cd src-tauri && cargo test --lib -- --ignored
```

---

## 🔌 Add Your Own Live Provider

AI Arsenal is built around a clean async `UsageProvider` trait in [`src-tauri/src/providers/mod.rs`](src-tauri/src/providers/mod.rs):

```rust
pub trait UsageProvider: Send + Sync {
    fn id(&self) -> &'static str;

    fn fetch<'a>(
        &'a self,
        settings: &'a AppSettings,
    ) -> Pin<Box<dyn Future<Output = ProviderSnapshot> + Send + 'a>>;
}
```

To add a new live AI monitor:
1. Create `src-tauri/src/providers/<your_provider>.rs` implementing `UsageProvider`.
2. Register `Box::new(your_provider::YourProvider)` inside `build_live_providers()` in `src-tauri/src/providers/mod.rs`.
3. It automatically gets concurrent polling, Arsenal Pulse ring integration, Tactical Advisor routing, Reset Horizon timeline nodes, predictive burn-rate sparklines, low-quota alerts, and menu bar summaries!

---

## 📁 Project Structure

```text
ai-arsenal/
├── .github/workflows/ci.yml        # Automated Windows & macOS CI (Vitest + Rust + Tauri)
├── docs/assets/                    # Animated hero GIF, live motion GIF & 2x Retina gallery
├── scripts/
│   ├── generate-icons.mjs          # Generates PNG, ICO & ICNS app icon assets
│   └── capture-showcase.mjs        # Reproducible macOS/Windows motion GIF & 2x capture
├── src/                            # React 19 + TypeScript menu bar / tray flyout
│   ├── components/
│   │   ├── ArsenalSlidebar.tsx     # 24-cell glowing Plasma Slidebar (debounced trackpad)
│   │   ├── ClockText.tsx           # Visibility-aware 1s & 60s quantized clock hooks
│   │   ├── LiveProvidersTab.tsx    # Bento/Detailed HUD, Pulse strip & 7-Day inspector
│   │   ├── ManualServicesTab.tsx   # Custom AI tracker with drag-reorder & hover capsules
│   │   ├── ResetHorizon.tsx        # Logarithmic Now → 5h → 24h → 7d reset radar
│   │   ├── SettingsTab.tsx         # 3-tab Settings Studio, acoustic visualizer & CLI status
│   │   ├── Sparkline.tsx           # Auto-scaled SVG sparkline + depletion forecast
│   │   └── TacticalAdvisor.tsx     # Live optimal coding-agent routing pill
│   ├── utils/
│   │   ├── format.ts               # Formatters + Vitest suite (format.test.ts)
│   │   └── platform.ts             # macOS / Windows runtime platform helpers
│   ├── api.ts                      # Typed Tauri IPC bridge (+ browser demo preview)
│   └── styles.css                  # Obsidian, Midnight, Frosted Glass & Light themes
└── src-tauri/                      # Rust native backend (Tauri v2)
    ├── tauri.conf.json             # Base Tauri v2 configuration (Windows & macOS)
    ├── tauri.macos.conf.json       # macOS transparent rounded flyout overrides
    └── src/
        ├── providers/
        │   ├── mod.rs              # UsageProvider trait, cached CLI discovery & diagnostics
        │   ├── antigravity.rs      # Official `agy usage --json` monitor
        │   ├── codex.rs            # Persistent `codex app-server` JSON-RPC + stderr tail
        │   └── claude.rs           # d_type JSONL dedup + PID-safe statusline bridge
        ├── monitor.rs              # FSEvents watcher, wake sync, tray memoization & alerts
        ├── sound.rs                # Zero-dependency PCM16 synth (afplay -v / winmm)
        ├── storage.rs              # Crash-safe sync_all + .bak recovery & per-bucket cap
        ├── tray_icon.rs            # 64×64 high-DPI dynamic RGBA radial icon renderer
        └── lib.rs                  # Menu bar/tray, Accessory policy, Edit menu & IPC
```

---

## 📄 License

Distributed under the **MIT License**. See [LICENSE](LICENSE) for details.

---

<div align="center">
  <sub>Built with Rust, Tauri v2, and React 19 — designed to stay out of your way until your quota matters.</sub>
</div>
