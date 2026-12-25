<div align="center">

<img src="docs/assets/hero-banner.png" alt="AI Arsenal — Native Windows System Tray Monitor" width="100%" />

<br />

[![CI](https://github.com/gungunfebrianza/ai-arsenal/actions/workflows/ci.yml/badge.svg)](https://github.com/gungunfebrianza/ai-arsenal/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-F59E0B?style=flat-square)](LICENSE)
![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-Native%20Backend-F74C00?style=flat-square&logo=rust&logoColor=white)
![React 19](https://img.shields.io/badge/React-19%20%2B%20TS-61DAFB?style=flat-square&logo=react&logoColor=black)
![Windows 11](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=flat-square&logo=windows&logoColor=white)
![Binary Size](https://img.shields.io/badge/Binary-~11.4%20MB-10B981?style=flat-square)
![Audit](https://img.shields.io/badge/npm%20audit-0%20vulnerabilities-10B981?style=flat-square)

**A razor-sharp, native Windows system tray HUD for monitoring your live AI quotas — Antigravity, OpenAI Codex, Claude Code, and every custom AI credit pool in your stack.**

[Live Demo](#-live-motion-preview) · [UI Showcase](#-ui-showcase) · [Features](#-key-features) · [Architecture](#-architecture) · [Quick Start](#-quick-start) · [Extending](#-add-your-own-live-provider)

</div>

---

## ⚡ Live Motion Preview

<div align="center">

<img src="docs/assets/ai-arsenal-motion.gif" alt="AI Arsenal live motion preview: Arsenal Pulse filtering, Claude 7-Day Activity Bars, Plasma Slidebar scrubbing, and theme switching" width="440" />

*Live capture of AI Arsenal in action: Arsenal Pulse provider focus, Claude 7-Day Activity bars, scrubbing the 24-cell Plasma Slidebar with its live delta pill & crimson low-balance warning, and instant Obsidian / Midnight / Light theme switching.*

</div>

---

## 🎨 UI Showcase

### Obsidian · Midnight · Light Themes

<div align="center">
  <img src="docs/assets/screen-themes-trio.png" alt="AI Arsenal themes: Obsidian, Midnight, and Light" width="100%" />
</div>

<br />

### Feature Views

<table>
  <tr>
    <td align="center" width="33.3%">
      <img src="docs/assets/screen-live-quota.png" alt="Live Quota & Arsenal Pulse" width="100%" />
      <br />
      <strong>Live Quota &amp; Arsenal Pulse</strong>
      <br />
      <sub>3-provider radial glance strip, segmented 5h/weekly bars, ticking reset countdowns &amp; burn-rate sparklines.</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="docs/assets/screen-claude-activity.png" alt="Claude Code 7-Day Activity & Live Quota" width="100%" />
      <br />
      <strong>Claude Code + 7-Day Activity</strong>
      <br />
      <sub>Deduplicated 5h/7d token telemetry, daily spark-bars, context window %, and live Anthropic quota via statusline bridge.</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="docs/assets/screen-manual-slidebar.png" alt="My Arsenal Plasma Slidebar" width="100%" />
      <br />
      <strong>My Arsenal Plasma Slidebar</strong>
      <br />
      <sub>24-cell glowing rail with magnetic 25% ticks, floating delta readout, crimson &lt;20% alert glow &amp; quick steppers.</sub>
    </td>
  </tr>
</table>

---

## ✨ Key Features

### 1. Live Multi-Provider Telemetry (Zero Hacks, Official Interfaces Only)

| Provider | Data Source | What It Tracks | Refresh Strategy |
| :--- | :--- | :--- | :--- |
| **Google Antigravity** | Official `agy usage --json` CLI (`CREATE_NO_WINDOW`) | **Gemini Models** (5h & weekly) + **Partner Models via Antigravity** (5h & weekly), exact reset countdowns, burn rate & sparklines | Concurrent background poll (configurable 30s–10m) |
| **OpenAI Codex** | Persistent official `codex app-server --stdio` JSON-RPC (`account/rateLimits/read`) | ChatGPT plan tier, **5-hour** & **weekly** remaining %, reset countdowns, credits & access status | Persistent background stdout reader (`<50ms` reads, clean `Drop` shutdown) |
| **Claude Code** | Incremental `~/.claude/projects/**/*.jsonl` scanner + non-invasive `statusline-toolkit` plugin | Deduplicated **5h & 7d** tokens/turns, **7-Day Activity Bars**, active model, context %, session cost, and exact **Anthropic 5h & 7d %** quota | Incremental byte-offset cache + `<1s` fast-path file watcher |

### 2. Unique 24-Cell Plasma Slidebar (`My Arsenal`)
Track **Cursor Pro**, **OpenRouter Credits**, **Midjourney GPU Minutes**, **DeepSeek API**, **Perplexity**, or any custom AI pool (`%`, `Credits`, `USD ($)`, or `Requests`):
- **Tactile Energy Rail**: 24 illuminated LED cells with magnetic 25% milestone snaps (hold `Shift` for free precision).
- **Floating Telemetry Pill**: Tracks the thumb while dragging and displays the live value plus real-time delta (`-120 req`, `+$4.50`), edge-clamped so it never clips.
- **Adaptive Health Glow**: Preserves your service's brand accent normally, then switches to a pulsing crimson warning glow when remaining balance drops below `20%`.
- **Multiple Input Modes**: Drag, click + scroll wheel, keyboard arrows (`Home`/`End`/`Shift+Arrow`), quick `-10% / - / + / +10%` chips, click-to-type exact value, and instant **Refill/Reset** with shimmer feedback.
- **Per-Service Low-Balance Alerts**: Optional custom notification threshold per manual service + Compact/Expanded view toggle and persisted reordering.

### 3. Native Windows 10/11 Tray Craft
- **Dynamic 64×64 High-DPI Tray Icon**: Pure Rust anti-aliased RGBA radial ring with bold `5×7` scaled percentage digits — emerald (`≥50%`), amber (`20–49%`), crimson (`<20%`).
- **Windows 11 Hardware Rounded Corners**: Applies native `DwmSetWindowAttribute` (`DWMWCP_ROUND`) with smart top/bottom taskbar & multi-monitor negative-coordinate positioning.
- **Zero Background CPU Waste**: Visibility-aware isolated 1-second clock (`useSyncExternalStore`) pauses completely when hidden in the tray.
- **Global Hotkey & Quick Dismiss**: Press `Ctrl+Shift+A` (customizable in Settings) from any app to toggle AI Arsenal; press `Esc` to dismiss drawers or minimize back to the tray.
- **Low-Quota Desktop Notifications**: Native Windows notifications with configurable warning/critical thresholds, hysteresis, and automatic reset after quota refresh.
- **Start with Windows & Backups**: Bidirectional tray/Settings auto-start toggle, plus timestamped atomic **Save Backup** (to Downloads), **Copy JSON**, and validated **Import JSON** restore.

---

## 🏗 Architecture

```mermaid
flowchart LR
    subgraph Sources["Official Local Sources"]
        AGY["agy usage --json<br/>(Antigravity CLI)"]
        CDX["codex app-server --stdio<br/>(Persistent JSON-RPC)"]
        CLD["~/.claude/projects/*.jsonl<br/>+ Statusline Bridge Plugin"]
    end

    subgraph Rust["Rust Native Core (src-tauri)"]
        PROV["UsageProvider Trait<br/>(Concurrent Poller + Fast-Path)"]
        STORE["Atomic Storage &amp; History<br/>(7d Burn-Rate + Sparklines)"]
        TRAY["64×64 RGBA Tray Renderer<br/>+ Tray Menu + DWM Corners"]
        ALERT["Threshold Alerts<br/>+ Global Hotkey"]
    end

    subgraph UI["React 19 + TypeScript Flyout"]
        PULSE["Arsenal Pulse Strip<br/>&amp; Live Quota Cards"]
        SLIDE["My Arsenal<br/>24-Cell Plasma Slidebar"]
        SET["Settings, Themes &amp;<br/>JSON Backup"]
    end

    AGY --> PROV
    CDX --> PROV
    CLD --> PROV
    PROV --> STORE
    PROV --> TRAY
    PROV --> ALERT
    PROV -- "Tauri IPC &amp; Events" --> UI
    STORE <--> UI
```

---

## ⌨️ Controls & Shortcuts

| Action | Shortcut / Interaction |
| :--- | :--- |
| Toggle AI Arsenal from anywhere | `Ctrl + Shift + A` *(customizable in Settings)* |
| Close drawer or minimize to tray | `Esc` |
| Pin flyout open (disable auto-hide on blur) | Click **Pin** icon in top bar |
| Focus a single provider | Click its radial ring in the **Arsenal Pulse** strip |
| Free-precision slidebar drag (bypass 25% snaps) | Hold `Shift` while dragging |
| Fine-tune slidebar via scroll wheel | Click/focus rail (or hold `Shift`/`Alt`) + scroll |
| Keyboard scrub on slidebar | `←` / `→` (`Shift` for 5×), `Home` (0%), `End` (100%) |
| Type exact numeric value | Click the numeric readout under any slidebar |

---

## 🚀 Quick Start

### Prerequisites
- **Windows 10 / 11** (WebView2 runtime — built into Windows 11)
- **Node.js 20+** and **Rust / Cargo** (MSVC toolchain)
- Optional live providers (AI Arsenal works with any subset you have installed):
  - **Antigravity CLI**: `agy login` (verify with `agy usage --json`)
  - **OpenAI Codex CLI**: `codex login`
  - **Claude Code**: Run Claude Code locally; optionally enable the 1-click non-invasive `statusline-toolkit` plugin in **Settings → Claude Code Bridge**

### Run & Build

```bash
# 1. Clone and install frontend dependencies
git clone https://github.com/gungunfebrianza/ai-arsenal.git
cd ai-arsenal
npm install

# 2. Run in hot-reload development mode
npm run tauri:dev

# 3. Build standalone Windows executable (~11.4 MB)
npx tauri build --no-bundle

# 4. Launch the compiled tray app (Git Bash / MSYS2)
./src-tauri/target/release/ai-arsenal.exe &
```

### Testing

```bash
# Frontend unit tests (Vitest)
npm test

# Offline Rust unit tests (CI-safe, 0.00s)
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
3. It automatically gets concurrent polling, Arsenal Pulse ring integration, burn-rate sparklines, history tracking, low-quota desktop alerts, and tray tooltip summaries!

---

## 📁 Project Structure

```text
arsenal/
├── .github/workflows/ci.yml        # Automated Windows CI (Vitest + Rust + Tauri build)
├── docs/assets/                    # Hero banner, UI screenshots & interactive motion GIF
├── scripts/
│   ├── generate-icons.mjs          # Generates PNG & ICO tray/app icon assets
│   └── capture-showcase.mjs        # Reproducible 2x screenshot & motion GIF capture
├── src/                            # React 19 + TypeScript tray flyout
│   ├── components/
│   │   ├── ArsenalSlidebar.tsx     # 24-cell glowing Plasma Slidebar
│   │   ├── ClockText.tsx           # Visibility-aware isolated countdown clock
│   │   ├── LiveProvidersTab.tsx    # Arsenal Pulse, quota cards & 7-Day Activity bars
│   │   ├── ManualServicesTab.tsx   # Custom AI tracker with presets, alerts & reorder
│   │   ├── SettingsTab.tsx         # Themes, hotkeys, alerts, bridge & JSON backups
│   │   └── Sparkline.tsx           # Memoized SVG area sparkline
│   ├── utils/format.ts             # Formatters + Vitest suite (format.test.ts)
│   ├── api.ts                      # Typed Tauri IPC bridge (+ browser demo preview)
│   └── styles.css                  # Obsidian, Midnight & Light semantic theme tokens
└── src-tauri/                      # Rust native backend (Tauri v2)
    └── src/
        ├── providers/
        │   ├── mod.rs              # Extensible UsageProvider trait
        │   ├── antigravity.rs      # Official `agy usage --json` monitor
        │   ├── codex.rs            # Persistent `codex app-server` JSON-RPC client
        │   └── claude.rs           # Incremental JSONL dedup + statusline bridge
        ├── monitor.rs              # Single-flight poller, fast-path watcher & alerts
        ├── storage.rs              # Atomic JSON persistence & burn-rate engine
        ├── tray_icon.rs            # 64×64 high-DPI dynamic RGBA radial icon renderer
        └── lib.rs                  # Tray menu, Win11 DWM corners, hotkey & IPC commands
```

---

## 📄 License

Distributed under the **MIT License**. See [LICENSE](LICENSE) for details.

---

<div align="center">
  <sub>Built with Rust, Tauri v2, and React 19 — designed to stay out of your way until your quota matters.</sub>
</div>
