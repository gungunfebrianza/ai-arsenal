# AI Arsenal

A lightweight native Windows system tray application built with **Tauri v2 (Rust + React + TypeScript)** to monitor **Google Antigravity** quota usage in real time alongside your other AI services.

## Features

- **Live Antigravity Telemetry**: Polls the official `agy usage --json` CLI silently in the background (no console popups) and displays 5-hour and weekly remaining limits for both **Gemini Models** and **Claude & GPT Partner Models** with live ticking reset countdowns.
- **Live OpenAI Codex Telemetry**: Queries the official `codex app-server --stdio` JSON-RPC endpoint (`account/rateLimits/read`) silently to display your live ChatGPT/Codex plan, 5-hour and weekly remaining limits, reset countdowns, and credit status.
- **Live Claude Code Telemetry**: Reads deduplicated rolling 5-hour and 7-day token & turn activity (plus a 7-day daily activity bar chart) directly from `~/.claude/projects/**/*.jsonl`, alongside a non-invasive `~/.claude/statusline-plugins/ai_arsenal_bridge.py` plugin (for `statusline-toolkit`) that captures exact Anthropic 5-hour & 7-day remaining % quota bars, active model, context window %, and session cost on every Claude Code turn.
- **Dynamic 64×64 High-DPI System Tray Icon & Arsenal Pulse**: Generates an anti-aliased radial gauge ring with percentage digits directly in the Windows tray, a 3-provider **Arsenal Pulse** glance strip, live quota summary in the tray right-click menu, and native Windows 11 rounded corners.
- **Global Hotkey, Themes & Backups**: Toggle the flyout from anywhere (`Ctrl+Shift+A` default, customizable), switch between **Obsidian / Midnight / Light / System** themes, set per-service low-balance alerts on manual AI tools, and export/import JSON backups.
- **Local Usage History & Burn-Rate Sparklines**: Stores rolling 7-day quota snapshots locally, computes hourly burn rate (`-%/hr`) and estimated time remaining, and renders SVG trend sparklines.
- **Low-Quota Desktop Alerts**: Native Windows notifications when any monitored bucket crosses your configurable warning (default 20%) or critical (default 10%) threshold, with automatic reset after quota refresh.
- **Manual AI Arsenal + Unique Plasma Slidebar**: Add any other AI tool (presets for Claude Pro, ChatGPT Plus, Cursor Pro, OpenRouter, Midjourney, DeepSeek, or custom services) supporting `%`, `Credits`, `USD ($)`, or `Requests`, and scrub values using the custom segmented plasma-rail slidebar (drag, scroll wheel, arrow keys, magnetic 25% ticks, floating delta pill, quick steppers, or click-to-type).
- **Start with Windows & Pinned Flyout**: Toggle auto-launch at Windows login from Settings or the tray right-click menu, and pin/unpin the borderless tray flyout window.
- **Extensible Provider Architecture**: Implement `UsageProvider` in `src-tauri/src/providers/mod.rs` to plug in future live AI monitors cleanly.

## Prerequisites

- **Antigravity CLI (`agy`)** installed and signed in (`agy login`), verified via `agy usage --json`.
- **Node.js 20+** and **Rust / Cargo** (with Windows MSVC Build Tools & WebView2).

## Development & Build

```powershell
# Install frontend dependencies
npm install

# Run in development mode (hot-reloading tray app)
npm run tauri:dev

# Build standalone Windows binary & installer
npm run tauri:build
```

## Architecture

```text
arsenal/
├── src/                        # React + TypeScript tray flyout UI
│   ├── components/
│   │   ├── ArsenalSlidebar.tsx # Custom segmented plasma-rail slidebar
│   │   ├── LiveProvidersTab.tsx
│   │   ├── ManualServicesTab.tsx
│   │   ├── SettingsTab.tsx
│   │   └── Sparkline.tsx
│   ├── api.ts                  # Typed Tauri IPC commands & events
│   └── styles.css
└── src-tauri/                  # Rust native backend
    └── src/
        ├── providers/
        │   ├── mod.rs          # Extensible UsageProvider trait
        │   └── antigravity.rs  # Official `agy usage --json` monitor
        ├── tray_icon.rs        # Dynamic 32x32 RGBA radial gauge icon renderer
        ├── monitor.rs          # Background poller, alerts, tray updates
        ├── storage.rs          # Atomic JSON persistence & burn-rate engine
        ├── models.rs
        └── lib.rs              # Tray menu, flyout positioning, IPC commands
```
