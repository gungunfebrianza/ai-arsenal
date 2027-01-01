# AI Arsenal — Architecture (Recovered)

> **Document type:** Architecture recovery record (Phase 0).
> **Companion documents:** [FEATURES.md](FEATURES.md) (capability registry) · [EXTERNALITIES.md](EXTERNALITIES.md) (findings & reconciliation registry).
> **Authoritative for:** subsystems (`SYS-*`), execution flows, data/state architecture, invariants, resource/failure analysis.

| Field | Value |
| :--- | :--- |
| Repository | `ai-arsenal` (GitHub remote referenced by README: `gungunfebrianza/ai-arsenal`) |
| Branch | `main` |
| Baseline commit | `9abca8887a8d0f97945851f7323a6a30ea9c41ff` (`9abca88`) |
| Investigation date | 2027-01-02 |
| Working tree at baseline | Clean (no uncommitted changes) |
| History | 18 commits, all dated 2026-12-26 (single-day development burst) |
| Scope | All tracked source (`src/`, `src-tauri/src/`, `scripts/`), manifests, lockfiles, Tauri config, capabilities, CI workflow, README, docs assets (existence/reference only) |
| Exclusions | `node_modules/`, `src-tauri/target/`, `src-tauri/gen/` (generated schemas), `dist/` (build output), binary assets (not content-inspected), `styles.css` inspected by selector scan only (not line-by-line) |

## Evidence classifications

`VERIFIED` reproducible evidence within stated scope · `OBSERVED` seen directly in repository · `INFERRED` reasonable conclusion from indirect evidence · `SUSPECTED` possible issue needing investigation · `UNKNOWN` insufficient evidence · `CONTRADICTED` evidence conflicts with an existing claim.

## Checks executed during this audit (at baseline `9abca88`)

| Check | Result | Classification |
| :--- | :--- | :--- |
| `npx vitest run` | 1 file, **5/5 passed** (Vitest 5.1.2) | VERIFIED |
| `npx tsc --noEmit -p tsconfig.json` | Exit 0, no diagnostics | VERIFIED |
| `cargo test --lib --offline` (in `src-tauri/`) | **29 passed, 0 failed, 3 ignored** (ignored = live provider tests) | VERIFIED |
| `cargo check --offline --lib` | 0 warnings (no `dead_code` warnings in non-test build) | VERIFIED |
| `cargo clippy --offline --lib` | 3 lints: complex type, collapsible `if`, same-type cast | VERIFIED |
| CSS selector reference scan (heuristic) | 4 class names in `styles.css` with no TS/TSX reference (see EXT-020) | OBSERVED |

### Checks re-run after Phase 1 (2027-01-02, commit `5bfe33f` on branch `phase-1-feedback-settings-integrity`)

| Check | Result | Classification |
| :--- | :--- | :--- |
| `npx vitest run` | 2 files, **20/20 passed** (5 baseline + 15 in `src/App.settings.test.tsx`; the 13 EXT-001/002/030 regression tests failed before the fix) | VERIFIED |
| `npx tsc --noEmit` | Exit 0 | VERIFIED |
| `npm run build` | Success (writes git-ignored `dist/`) | VERIFIED |
| `cargo test --lib --offline` | **34 passed, 0 failed, 3 ignored** (+5 `merge_settings_patch` tests) | VERIFIED |
| `cargo check --offline --lib` / `cargo clippy --offline --lib` | 0 warnings / same 3 lints as baseline | VERIFIED |

**Not executed (by design):** `npm run build` / `vite build` (writes `dist/`), `tauri build`, `npm audit` (network), live `--ignored` provider tests (invoke real CLIs/accounts), `scripts/capture-showcase.mjs` and `scripts/generate-icons.mjs` (overwrite tracked assets), interactive app runtime. **Side effect:** the Rust checks created/updated the git-ignored build cache `src-tauri/target/`; no tracked file changed.

---

## A1. Executive Summary

**Purpose (OBSERVED, README + code):** A local desktop utility that lives in the macOS menu bar / Windows system tray and shows remaining usage quota for AI coding agents — Google Antigravity (`agy` CLI), OpenAI Codex (`codex app-server` JSON-RPC), and Claude Code (local `~/.claude` logs + an optional statusline bridge) — plus user-maintained "manual" credit pools (Cursor, OpenRouter, etc.).

**Primary users (INFERRED):** Individual developers running one or more AI coding CLIs on their own workstation. Single-user, single-machine; no accounts, no server.

**Major responsibilities:**
1. Periodically collect quota snapshots from three local, officially-exposed interfaces (no network calls by this app itself — OBSERVED: no HTTP client dependency in `Cargo.toml`).
2. Persist settings, manual services, quota history, and reminder state as JSON in the OS app-data directory.
3. Derive analytics (burn rate, sparkline, depletion forecast, expiring quota).
4. Alert via OS notifications + synthesized sounds (low quota, unused quota before reset).
5. Render a dynamic tray icon and a 440×660 React flyout.

**Development maturity (INFERRED):** Early but polished prototype — version `0.1.0`, 18 commits in one day, strong defensive engineering in storage/concurrency, CI on macOS + Windows, no release pipeline, no logging, thin UI test coverage. Operational use is **UNKNOWN**.

**Architectural style:** Tauri v2 desktop app — Rust "native core" owning all state, persistence, and OS integration; React 19 webview as a thin view layer talking over Tauri IPC (commands + events). Internally the Rust side is a **shared-state actor-ish monolith**: one `AppState` behind async mutexes, a background poll loop, a file-watcher task, and a sound worker thread.

**Major characteristics:** single source of truth in Rust (`SharedInner`); monotonic `revision` to order UI updates; atomic/fsync'd JSON storage with `.bak` recovery; provider plug-in trait (`UsageProvider`); heavy frontend visual logic with duplicated policy constants.

**Significant uncertainties:** Stability of the three external data contracts (`agy usage --json` schema, Codex `account/rateLimits/read` schema, Claude Code statusline stdin `rate_limits` field and the third-party `statusline-toolkit` loader) — all UNKNOWN beyond fixtures in tests. Real-world resource usage is unmeasured.

---

## A2. System Context

**Human actors:** the workstation user (views flyout, edits manual services, changes settings, clicks tray menu, receives notifications).

**External systems (all local processes/files — no remote API is called by this codebase):**

| External | Interface | Direction | Evidence |
| :--- | :--- | :--- | :--- |
| Antigravity CLI `agy` | Child process `agy usage --json` per poll, 15 s timeout | read | `providers/antigravity.rs::fetch_antigravity` |
| OpenAI Codex CLI `codex` | Long-lived child `codex app-server --stdio`, JSON-RPC `initialize` → `account/rateLimits/read`, 12 s timeout | read | `providers/codex.rs::connect_codex`, `query_codex_rpc` |
| Claude Code data dir `~/.claude/projects/**/*.jsonl` | Incremental file reads | read | `providers/claude.rs::scan_local_claude_activity` |
| Claude Code statusline + third-party `statusline-toolkit` loader | App **writes** `~/.claude/statusline-plugins/ai_arsenal_bridge.py`; bridge writes `~/.claude/ai-arsenal-claude-telemetry.json` | write + read | `claude.rs::install_bridge_plugin`, `BRIDGE_PLUGIN_SOURCE` |
| OS notification center | `tauri-plugin-notification` | write | `monitor.rs::dispatch_notification` |
| OS audio | macOS `/usr/bin/afplay`; Windows `winmm!PlaySoundW` | write | `sound.rs::platform` |
| OS login items | `tauri-plugin-autostart` (macOS LaunchAgent, `--minimized`) | read/write | `lib.rs::run`, `set_autostart` |
| OS global hotkeys | `tauri-plugin-global-shortcut` | register | `lib.rs::register_global_shortcut` |
| Filesystem (app data, Downloads) | JSON files | read/write | `storage.rs`, `lib.rs::export_backup_to_downloads` |

**Trust boundaries (INFERRED):**
- **TB-1 Webview ↔ Rust:** webview is trusted-ish local UI; all IPC inputs are re-sanitized in Rust (`clean_settings`, `sanitize_*`). CSP is disabled (`"csp": null`) — see EXT-011.
- **TB-2 Rust ↔ external CLIs:** CLI stdout/JSON is untrusted input parsed with `serde` into typed structs; values clamped (`remaining_fraction.clamp(0,1)`).
- **TB-3 Rust → Claude Code plugin directory:** the app writes executable Python into another tool's plugin directory and silently re-writes it at startup if it differs (`upgrade_bridge_plugin_if_outdated`) — see EXT-016.
- **TB-4 Backup import:** user-supplied JSON, version-checked and sanitized (`sanitize_backup_payload`).

**Data ownership:** AI Arsenal owns its app-data JSON files and the two `~/.claude/ai-arsenal-*` / `ai_arsenal_bridge.py` files. It only reads Claude/Codex/Antigravity-owned data.

```mermaid
flowchart LR
    User(["Workstation user"])
    subgraph Host["User workstation (macOS 12+ / Windows 10-11)"]
        App["AI Arsenal<br/>(Tauri v2 app)"]
        AGY["agy CLI<br/>usage --json"]
        CDX["codex CLI<br/>app-server --stdio"]
        CLD["~/.claude/projects/*.jsonl"]
        SLT["statusline-toolkit<br/>(third-party, loads ~/.claude/statusline-plugins)"]
        TEL["~/.claude/ai-arsenal-claude-telemetry.json"]
        OS["OS services:<br/>tray/menu bar, notifications,<br/>audio, login items, hotkeys"]
        FS["App data dir JSON<br/>+ Downloads backups"]
    end
    User -->|"clicks, hotkey, edits"| App
    App -->|"notifications, tray icon, sound"| User
    App -->|"spawn per poll"| AGY
    App -->|"persistent JSON-RPC"| CDX
    App -->|"incremental read"| CLD
    App -->|"writes bridge .py"| SLT
    SLT -->|"bridge writes"| TEL
    App -->|"read + watch"| TEL
    App <--> OS
    App <--> FS
```

---

## A3. Technology Stack

Versions from `package-lock.json` and `src-tauri/Cargo.lock` (VERIFIED by reading lockfiles).

| Technology | Constraint → Locked | Purpose | Evidence | Criticality | Known limitations |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Rust (edition 2021) | toolchain not pinned (no `rust-toolchain` file) | Native core | `Cargo.toml` | Critical | CI uses `dtolnay/rust-toolchain@stable` (floating) |
| Tauri | `2` → 2.13.1 (feature `tray-icon`) | App host, IPC, tray, windows | `Cargo.toml`, `lib.rs` | Critical | CSP disabled in config |
| tauri-plugin-notification | `2` → 2.8.1 | OS notifications + action "Open" | `monitor.rs::dispatch_notification` | High | macOS requires user permission |
| tauri-plugin-autostart | `2` → 2.7.0 | Login item, `--minimized` | `lib.rs::run` | Medium | — |
| tauri-plugin-single-instance | `2` → 2.5.5 | Re-launch shows flyout | `lib.rs::run` | Medium | — |
| tauri-plugin-global-shortcut | `2` → 2.4.1 | Toggle hotkey | `lib.rs::register_global_shortcut` | Medium | `unregister_all()` on every change |
| tokio | `1` → 1.55.0 (macros,time,process,sync,rt-multi-thread) | Async tasks, child processes, mutexes | all Rust modules | Critical | — |
| notify | `8` → 8.2.2 | FSEvents/ReadDirectoryChangesW watcher | `monitor.rs::spawn_claude_telemetry_watcher` | Medium | Non-recursive watch of `~/.claude` only |
| serde / serde_json | `1` → 1.0.230 / 1.0.157 | (De)serialization of IPC, storage, CLI output | everywhere | Critical | — |
| chrono | `0.4` → 0.4.46 | Time math, RFC3339 | everywhere | Critical | Timestamps stored as strings, re-parsed often |
| uuid | `1` → 1.30.0 (v4) | Manual service ids, temp file names | `lib.rs`, `storage.rs` | Low | — |
| React / React DOM | `^19.1.0` → 19.3.1 | Flyout UI | `src/` | Critical | — |
| @tauri-apps/api | `^2.5.0` → 2.13.0 | `invoke`, `listen` | `src/api.ts` | Critical | — |
| @tauri-apps/plugin-autostart (JS) | `^2.3.0` → 2.7.0 | — | **not imported in `src/`** | None observed | See EXT-010 |
| @tauri-apps/plugin-notification (JS) | `^2.2.2` → 2.8.1 | — | **not imported in `src/`** | None observed | See EXT-010 |
| lucide-react | `^0.511.0` → 0.511.0 | Icons | `src/components/*` | Low | — |
| TypeScript | `^5.8.3` → 5.9.3 (strict, `noUnusedLocals`) | Type checking | `tsconfig.json` | High | `noEmit`; Vite does transpilation |
| Vite + @vitejs/plugin-react | `^6.3.5` → 6.4.6 / 4.7.0 | Dev server (port 1420) & bundler | `vite.config.ts` | High | — |
| Vitest | `^5.1.2` → 5.1.2 | Frontend unit tests | `src/utils/format.test.ts` | Medium | Only pure formatters tested |
| @tauri-apps/cli | `^2.5.0` → 2.13.1 | Build/dev orchestration | `package.json` | High | — |
| GitHub Actions | `actions/checkout@v4`, `setup-node@v4` (Node 22), `swatinem/rust-cache@v2` | CI | `.github/workflows/ci.yml` | Medium | No Linux job, no release job |

Lockfile sizes: 467 crates in `Cargo.lock`; 152 entries in `package-lock.json` (OBSERVED).

---

## A4. Repository Structure

| Path | Responsibility | Depends on | Depended on by | Cohesion |
| :--- | :--- | :--- | :--- | :--- |
| `src-tauri/src/lib.rs` (1441 LOC) | App bootstrap (`run`), tray menu + handlers, flyout positioning, global shortcut, **all IPC commands** (18 at baseline, 19 since Phase 1), input sanitizers, macOS Edit menu, Win11 DWM corners | every other Rust module | `main.rs` | **Low** — host, command layer, validation and orchestration mixed (EXT-024) |
| `src-tauri/src/monitor.rs` (1495 LOC) | `AppState`/`SharedInner`, poll orchestration, snapshot application, threshold alerts, reset reminders, tray appearance, Claude file watcher, wake sync | models, providers, storage, sound, tray_icon | lib.rs | Medium — orchestration + alert policy + tray presentation |
| `src-tauri/src/models.rs` | Serde DTOs shared by IPC & storage (camelCase) | serde | all | High |
| `src-tauri/src/storage.rs` | Atomic JSON persistence, `.bak`/quarantine recovery, history recording, **burn-rate analytics** | models | monitor, lib | Medium — analytics not a storage concern (EXT-024) |
| `src-tauri/src/providers/mod.rs` | `UsageProvider` trait, provider registry, CLI discovery + PATH augmentation cache, diagnostics | models | monitor, lib, providers/* | High |
| `src-tauri/src/providers/{antigravity,codex,claude}.rs` | One provider each (+ Claude bridge install/remove) | providers/mod, models | monitor via registry; lib (bridge, codex shutdown) | High |
| `src-tauri/src/sound.rs` | PCM16 synthesis, single latest-wins worker thread, platform playback | std, winmm/afplay | monitor, lib | High |
| `src-tauri/src/tray_icon.rs` | 64×64 RGBA ring + digit renderer | tauri::image | monitor, lib | High |
| `src-tauri/tauri.conf.json`, `tauri.macos.conf.json`, `capabilities/default.json` | Window config, bundle, ACL permissions | — | build | — |
| `src/App.tsx` | Root component: payload store, revision gate, toasts, tabs, keyboard shortcuts, theme sync | api, components | main.tsx | Medium |
| `src/api.ts` | Typed IPC wrappers + **browser demo-mode branches** | @tauri-apps/api, demoData | App | Medium (two modes in one module) |
| `src/types.ts` | Hand-written TS mirror of `models.rs` | — | all TS | High (but manually synced — EXT-006) |
| `src/components/LiveProvidersTab.tsx` | Live HUD (Pulse strip, bucket cards, activity bars, expiring banner, bridge hint) | ClockText, Sparkline, TacticalAdvisor, ResetHorizon, format | App | Medium |
| `src/components/TacticalAdvisor.tsx`, `ResetHorizon.tsx`, `Sparkline.tsx` | Derived visualizations/recommendations computed client-side | ClockText, format | LiveProvidersTab | High individually; policy duplicated (EXT-003/004/023) |
| `src/components/ManualServicesTab.tsx`, `ArsenalSlidebar.tsx` | Manual service CRUD UI + custom slider control | format, ClockText | App, SettingsTab (slider) | High |
| `src/components/SettingsTab.tsx` | Settings Studio (3 sections) | ArsenalSlidebar | App | Medium |
| `src/components/ClockText.tsx` | Visibility-aware shared 1 s clock store (`useSyncExternalStore`) | format | UI components | High |
| `src/utils/format.ts` (+ `.test.ts`) | Pure formatters, health colors | types | components | High |
| `src/demoData.ts` | Static demo payload for `?demo=1` in a plain browser | types | api.ts | High (isolated by runtime check) |
| `src/styles.css` (2832 LOC) | All styling, 5 themes via `:root[data-theme=…]` | — | all components | Single large file |
| `scripts/capture-showcase.mjs` | Builds frontend, serves `dist/`, drives Chrome via CDP, ffmpeg → `docs/assets/*` | Chrome, ffmpeg, npm | manual use only (not an npm script) | High |
| `scripts/generate-icons.mjs` | Pure-JS PNG/ICO/ICNS generation → `src-tauri/icons/` | node:zlib | manual use only | High |
| `docs/assets/` | README media (3.5 MB) | — | README | — |
| `.github/workflows/ci.yml` | macOS + Windows: `npm ci`, `npm test`, `npm run build`, `cargo test --lib`, `tauri build --no-bundle` | — | — | High |

No workspaces/monorepo; one npm package and one Cargo crate (`ai_arsenal_lib`, crate types `staticlib, cdylib, rlib` — mobile-template default, INFERRED). No vendored code. Generated: `src-tauri/gen/schemas` (ignored), `dist/` (ignored).

---

## A5. Subsystem Registry

Confidence legend: **H** high (directly read), **M** medium (partly inferred), **L** low.

### SYS-001 — Native Host, Tray Menu & Flyout Window
- **Responsibility:** Bootstrap Tauri, plugins, tray icon + context menu, flyout show/hide/toggle/positioning, blur-to-hide with bounce suppression, macOS Accessory policy + Edit menu, all-Spaces visibility, Win11 rounded corners, single-instance, `--minimized` launch, shutdown hooks.
- **Paths / symbols:** `lib.rs::run`, `show_flyout`, `hide_flyout`, `toggle_flyout`, `position_flyout_window`, `resolve_tray_rect`, `apply_windows11_rounded_corners`, `register_global_shortcut`, `swap_global_shortcut`; menu ids `MENU_*`.
- **Entry points:** OS process start (`main.rs::main`), tray left-click, tray menu events, global shortcut, notification action `open`/`tap`, macOS `RunEvent::Reopen`, second instance launch.
- **Public interfaces:** emits `arsenal://visibility` (bool); commands `is_window_visible`, `hide_window`, `quit_app`.
- **Dependencies:** SYS-003 (state, `poll_once`, `sync_on_flyout_open`), SYS-005, SYS-011, SYS-008 (shutdown).
- **State ownership:** `SharedInner.last_blur_hide_at`, `autostart_menu_item`, `tray_handles` (written once at setup).
- **Persistence:** tray toggles persist settings via SYS-010.
- **Failure behavior:** most OS calls are `let _ =` (ignored); shortcut registration failure at boot is ignored; `app_data_dir` failure panics (`expect`).
- **Recovery:** none beyond retry-on-next-action.
- **Features:** FEAT-008, FEAT-009, FEAT-022, FEAT-023, FEAT-024. **Externalities:** EXT-002, EXT-008, EXT-024.
- **Confidence:** H.

### SYS-002 — IPC Command & Validation Layer
- **Responsibility:** 19 `#[tauri::command]` handlers (18 at baseline + `patch_settings`); sanitize all webview input; serialize read-modify-persist-commit under `write_lock`; return fresh `DashboardPayload`.
- **Paths / symbols:** `lib.rs::{get_dashboard_state, refresh_now, update_settings, patch_settings, set_autostart, upsert_manual_service, update_manual_service_value, reorder_manual_services, delete_manual_service, export_backup_json, export_backup_to_downloads, import_backup_json, set_claude_bridge, clear_usage_history, play_test_sound, send_test_notification, is_window_visible, hide_window, quit_app}`; sanitizers `clean_settings`, `sanitize_unit`, `sanitize_display_mode`, `sanitize_bounds`, `sanitize_backup_payload`.
- **Consumers:** `src/api.ts` (SYS-012).
- **State ownership:** none of its own; mutates `SharedInner` via SYS-003.
- **Failure behavior:** returns `Err(String)` to frontend; persistence failure aborts commit (commit-after-save ordering). Shortcut registration rolls back to previous hotkey on failure.
- **Features:** FEAT-005, FEAT-017, FEAT-020, FEAT-022, FEAT-023, FEAT-025, FEAT-004, FEAT-013, FEAT-012. **Externalities:** EXT-001 (frontend masks these errors), EXT-002, EXT-006, EXT-024, EXT-026.
- **Tests:** sanitizers only (`lib.rs::tests`, 4 tests). Confidence: H.

### SYS-003 — Monitor Core (State, Polling, Snapshot Application)
- **Responsibility:** Own `AppState` (single source of truth), build payloads, run background poll loop, single-flight polls, apply snapshots (history + alerts + reminders + tray + emit), wake-from-sleep catch-up, Claude telemetry watcher.
- **Paths / symbols:** `monitor.rs::{AppState, SharedInner, AppState::new, AppState::build_payload, poll_once, poll_single_provider, apply_snapshots, spawn_background_poller, spawn_claude_telemetry_watcher, sync_on_flyout_open}`.
- **Public interfaces:** emits `arsenal://state-updated` with `DashboardPayload`; `poll_trigger`/`watcher_trigger` `Notify` handles.
- **Concurrency primitives:** `inner: tokio::Mutex<SharedInner>`, `write_lock: tokio::Mutex<()>` (user mutations), `poll_lock: tokio::Mutex<()>` (single-flight polls).
- **Dependencies:** SYS-006..009, SYS-010, SYS-004, SYS-005.
- **Persistence:** history + reminder state saved off-lock via `spawn_blocking`.
- **Failure behavior:** provider task panic → snapshot silently dropped (`if let Ok(snap) = h.await`); persistence errors ignored for history/reminders; watcher setup failures `return` silently.
- **Features:** FEAT-005, FEAT-006, FEAT-010, FEAT-011, FEAT-013. **Externalities:** EXT-008, EXT-014, EXT-015, EXT-018.
- **Confidence:** H.

### SYS-004 — Alerting & Reset Reminder Engine
- **Responsibility:** Warn/critical threshold alerts with hysteresis (+5 pp), manual service low-balance alerts, 24h/12h/hourly unused-quota reminders with persisted dedup, notification text/cue composition, one sound per poll batch by priority.
- **Paths / symbols:** `monitor.rs::{is_long_reset_window, compute_reset_milestone_hour, collect_expiring_quotas, evaluate_reset_reminders, build_reset_reminder_notification, cue_priority, dispatch_notification, check_manual_service_alert}` and the alert loop in `apply_snapshots`.
- **State:** `alert_levels_sent` (in-memory only), `reset_reminders_sent` (persisted `notification_state.json`).
- **Features:** FEAT-010, FEAT-011, FEAT-019, FEAT-012. **Externalities:** EXT-003, EXT-004, EXT-015.
- **Tests:** 6 reminder tests in `monitor.rs::tests` (well covered); threshold alert loop untested. Confidence: H.

### SYS-005 — Tray Presentation
- **Responsibility:** Choose tray metric, render icon, tooltip (≤127 UTF-16), summary + reset-watch menu text, checkbox sync; memoized via `TRAY_CACHE`.
- **Paths / symbols:** `monitor.rs::{update_tray_appearance, find_tray_metric, lowest_bucket_in, summarize_providers, summarize_expiring, summarize_expiring_compact, truncate_utf16, short_provider_name}`; `tray_icon.rs::render_quota_tray_icon`.
- **Features:** FEAT-008. **Externalities:** EXT-003 (hardcoded 50/20 colors), EXT-005, EXT-007.
- **Tests:** tooltip length test only; renderer untested. Confidence: H.

### SYS-006 — Provider Framework & CLI Discovery
- **Responsibility:** `UsageProvider` trait; static registry `build_live_providers()`; home dir, tilde expansion, augmented `PATH` (Unix), binary resolution with cache and one refresh-on-miss; diagnostics.
- **Paths / symbols:** `providers/mod.rs::{UsageProvider, build_live_providers, collect_cli_diagnostics, resolve_cli_binary, augmented_path_env, configure_cli_command, invalidate_cli_cache, expand_tilde, is_executable_file}`.
- **Features:** FEAT-007. **Externalities:** EXT-005, EXT-020, EXT-025.
- **Confidence:** H.

### SYS-007 — Antigravity Provider
- **Paths / symbols:** `providers/antigravity.rs::{AntigravityProvider, fetch_antigravity, resolve_agy_binary, detect_agy_diagnostic, parse_tsv_fallback, slugify}`.
- **Behavior:** spawn `agy usage --json` (15 s timeout, `kill_on_drop`), strip pre-`{` prefix, require `status == "SUCCESS"` when present, map groups/buckets (bucket `id` taken **verbatim from CLI**), sort 5h before weekly, rename groups containing "claude" to "Partner Models (via Antigravity)"; fallback TSV parser on `response`.
- **Features:** FEAT-001. **Externalities:** EXT-007, EXT-012, EXT-022. Confidence: H (code); external schema UNKNOWN.

### SYS-008 — Codex Provider
- **Paths / symbols:** `providers/codex.rs::{CodexProvider, fetch_codex, query_codex_rpc, connect_codex, PersistentCodexConn, shutdown_codex_client, shutdown_codex_client_sync, snapshot_to_group, window_meta, format_plan_label}`; global `CODEX_CONN`.
- **Behavior:** one persistent child per binary path; background stdout reader routes responses by numeric `id` via `oneshot`; stderr tail (6 lines × 240 chars) for diagnostics; reconnect on error; kill on 12 s timeout; clean shutdown on quit/exit.
- **Features:** FEAT-002. **Externalities:** EXT-017, EXT-018. Confidence: H.

### SYS-009 — Claude Code Provider & Statusline Bridge
- **Paths / symbols:** `providers/claude.rs::{ClaudeProvider, fetch_claude, scan_local_claude_activity, collect_recent_jsonl_files, parse_jsonl_from_offset, ingest_jsonl_line, build_seven_day_series, build_claude_bucket, install_bridge_plugin, remove_bridge_plugin, upgrade_bridge_plugin_if_outdated, is_bridge_installed, telemetry_file_path}`; `JSONL_CACHE`; constant `BRIDGE_PLUGIN_SOURCE`.
- **Behavior:** recursive scan of `.jsonl` modified within 7d+1h; per-file byte-offset cache; dedup streaming chunks by `message.id`; totals = input+output+cache_read+cache_create tokens; 5h/7d windows; 7 local-day series. Rate limits only if telemetry file exists with `rate_limits.five_hour/seven_day`.
- **Features:** FEAT-003, FEAT-004, FEAT-006. **Externalities:** EXT-016, EXT-027. Confidence: H (code); external contract UNKNOWN.

### SYS-010 — Persistence & History Analytics
- **Paths / symbols:** `storage.rs::{AppStorage, write_json_atomic, load_json_with_recovery, migrate_legacy_dir_if_needed, cleanup_stale_tmp_files, record_snapshot_history, save_history, clear_history, enforce_per_bucket_cap, compute_burn_rates, downsample_points, next_history_seq}`.
- **Behavior:** see [A8](#a8-data-and-state-architecture).
- **Features:** FEAT-013, FEAT-025, FEAT-026, FEAT-032. **Externalities:** EXT-013, EXT-014, EXT-021, EXT-024. Confidence: H.

### SYS-011 — Sound Engine
- **Paths / symbols:** `sound.rs::{play_notification_sound, build_wav_pcm16, notes_for, sound_worker, cleanup_sound, SoundCue}`, `platform::{play_wav_async, play_system_alias_async, stop_sound}`.
- **Behavior:** one leaked `'static` worker + `Condvar`; a pending slot (latest wins); macOS writes `$TMPDIR/ai-arsenal-audio-<pid>.wav` and spawns `afplay`; Windows `PlaySoundW(SND_MEMORY|SND_ASYNC)` with buffer kept alive by the worker; Linux no-op.
- **Features:** FEAT-012. Confidence: H.

### SYS-012 — Frontend Shell, IPC Bridge & Clock
- **Paths / symbols:** `src/main.tsx`, `src/App.tsx::App` (`applyPayload` revision gate, `runPayloadAction`, `reportError`, `reportSuccess`, keyboard handler, theme effect), `src/api.ts` (all wrappers, `onDashboardUpdated`, `onVisibilityChanged`), `src/types.ts`, `src/components/ClockText.tsx` (`setNativeWindowVisible`, `useMinuteClockMs`, `CountdownText`, `RelativeTimeText`).
- **State ownership:** `data: DashboardPayload` (mirror of Rust state), `tab`, `providerFilterId`, `hudDensity` (localStorage `arsenal:hud-density`), toasts.
- **Features:** FEAT-024, FEAT-031, FEAT-021. **Externalities:** EXT-001, EXT-002, EXT-006. Confidence: H.

### SYS-013 — Live Quota UI & Client-side Analytics
- **Paths / symbols:** `LiveProvidersTab.tsx::{LiveProvidersTab, BucketCard, DailyActivityBars, ExpiringResetBanner, MiniRadialGauge}`, `TacticalAdvisor.tsx::TacticalAdvisor`, `ResetHorizon.tsx::{ResetHorizon, logPositionPct}`, `Sparkline.tsx::Sparkline`.
- **Features:** FEAT-014, FEAT-015, FEAT-016, FEAT-013 (presentation). **Externalities:** EXT-003, EXT-004, EXT-005, EXT-023. Confidence: H.

### SYS-014 — Manual Arsenal UI
- **Paths / symbols:** `ManualServicesTab.tsx::{ManualServicesTab, PRESETS, handleSlideCommit, handleDropReorder, poolSummary}`, `ArsenalSlidebar.tsx::ArsenalSlidebar`.
- **Features:** FEAT-017, FEAT-018. **Externalities:** EXT-003, EXT-026. Confidence: H.

### SYS-015 — Settings UI
- **Paths / symbols:** `SettingsTab.tsx::{SettingsTab, patch, flash, triggerSoundPreview}`; constants `THEMES`, `SOUND_STYLES`, `WINDOWS_SHORTCUTS`, `MAC_SHORTCUTS`, `MIN_UNUSED_OPTIONS`.
- **Features:** FEAT-020, FEAT-021, FEAT-022, FEAT-007, FEAT-004, FEAT-012, FEAT-025, FEAT-013. **Externalities:** EXT-001, EXT-002, EXT-007. Confidence: H.

### SYS-016 — Browser Demo Mode
- **Paths / symbols:** `src/demoData.ts::{isBrowserDemoMode, createDemoPayload}`; `isBrowserDemoMode()` branches in every `src/api.ts` function.
- **Activation:** plain browser (no `__TAURI_INTERNALS__`) **and** `?demo=1`; optional `?theme=`, `?tab=`.
- **Consumer:** `scripts/capture-showcase.mjs` (INFERRED from script serving `dist/` and Chrome CDP). **Features:** FEAT-027. **Externalities:** EXT-019. Confidence: H.

### SYS-017 — Build, CI & Asset Tooling
- **Paths:** `package.json` scripts, `vite.config.ts`, `tsconfig.json`, `src-tauri/tauri*.conf.json`, `src-tauri/build.rs`, `.github/workflows/ci.yml`, `scripts/*.mjs`.
- **Features:** FEAT-028, FEAT-029, FEAT-030. **Externalities:** EXT-022, EXT-028. Confidence: H.

---

## A6. Architectural Diagrams

### Component relationships (current, as implemented)

```mermaid
flowchart TB
    subgraph Web["Webview (React 19)"]
        APP["SYS-012 App.tsx<br/>payload mirror + revision gate"]
        API["api.ts (IPC + demo branches)"]
        LIVE["SYS-013 Live HUD<br/>Advisor / Horizon / Sparkline"]
        MAN["SYS-014 Manual Arsenal<br/>+ ArsenalSlidebar"]
        SET["SYS-015 Settings Studio"]
        DEMO["SYS-016 demoData.ts"]
        APP --> LIVE & MAN & SET
        APP --> API
        API -.->|"?demo=1, no Tauri"| DEMO
    end
    subgraph Core["Rust core (src-tauri)"]
        HOST["SYS-001 Host / tray / window"]
        CMD["SYS-002 IPC commands + sanitizers"]
        MON["SYS-003 Monitor core<br/>AppState / poll loop / watcher"]
        ALR["SYS-004 Alerts & reminders"]
        TRAY["SYS-005 Tray presentation"]
        PROV["SYS-006 Provider framework"]
        AG["SYS-007 Antigravity"]
        CX["SYS-008 Codex"]
        CL["SYS-009 Claude + bridge"]
        STO["SYS-010 Storage + burn rate"]
        SND["SYS-011 Sound"]
    end
    API -->|"invoke"| CMD
    MON -->|"emit state-updated"| API
    HOST -->|"emit visibility"| API
    HOST --> MON
    CMD --> MON
    CMD --> STO
    CMD --> CL
    MON --> PROV --> AG & CX & CL
    MON --> ALR --> SND
    MON --> TRAY
    MON --> STO
```

### Runtime architecture (tasks & threads)

```mermaid
flowchart LR
    subgraph Main["Main thread (Tauri event loop)"]
        EV["Tray / menu / window / shortcut events"]
    end
    subgraph Tokio["Tokio runtime"]
        POLL["Background poller<br/>sleep ≤120s slices, Notify wake"]
        WATCH["Claude telemetry watcher task<br/>250ms drain + ≥1s spacing"]
        CMDS["IPC command futures"]
        PT["Per-poll provider tasks (3, concurrent)"]
        CXR["Codex stdout reader + stderr tail tasks"]
        BLK["spawn_blocking: disk writes, JSONL scan, diagnostics"]
    end
    SNDT["arsenal-sound OS thread<br/>(Condvar, latest-wins)"]
    NOTIFY["notify crate watcher thread"]
    EV -->|"spawn"| CMDS
    POLL --> PT
    PT --> CXR
    PT --> BLK
    NOTIFY -->|"mpsc(4)"| WATCH
    WATCH -->|"poll_single_provider('claude')"| PT
    CMDS --> BLK
    POLL -.->|"alerts"| SNDT
```

### Data flow (one full poll)

```mermaid
sequenceDiagram
    participant L as Poll loop / refresh_now / tray Refresh
    participant M as monitor::poll_once
    participant P as Providers (AGY, Codex, Claude)
    participant S as SharedInner (inner mutex)
    participant D as AppStorage (spawn_blocking)
    participant T as Tray + Notifications + Sound
    participant W as Webview
    L->>M: call
    M->>M: acquire poll_lock (single-flight)
    M->>S: clone settings
    par Antigravity
        M->>P: agy usage JSON (timeout 15s)
    and Codex
        M->>P: account/rateLimits/read RPC (timeout 12s)
    and Claude
        M->>P: scan ~/.claude and read telemetry
    end
    M->>S: cli_diagnostics = collect (blocking pool)
    M->>S: apply_snapshots: revision++, providers, history, alerts, reminders
    S-->>M: (history_to_save, reminders_to_save, settings, tray handles)
    M->>D: save_history(seq), save_reset_reminder_state
    M->>T: update_tray_appearance, highest-priority sound, notifications
    M->>S: build_payload
    M->>W: emit arsenal://state-updated
    W->>W: applyPayload (drop if revision ≤ current)
```

### Persistence architecture

```mermaid
flowchart LR
    subgraph AppData["OS app data dir / com.aiarsenal.monitor (INFERRED path resolution by Tauri)"]
        SJ["settings.json + settings.json.bak"]
        MJ["manual_services.json + .bak"]
        HJ["history.json (no .bak)"]
        NJ["notification_state.json (no .bak)"]
        QJ["*.corrupt.TIMESTAMP.json (quarantine)"]
        TJ[".NAME.PID.UUID.tmp (staging, purged after 5 min)"]
    end
    LEG["../com.aiarsenal.app/* (legacy, copy-if-absent)"]
    DL["~/Downloads/ai-arsenal-backup-*.json"]
    CLH["~/.claude/statusline-plugins/ai_arsenal_bridge.py"]
    CLT["~/.claude/ai-arsenal-claude-telemetry.json"]
    TMPW["$TMPDIR/ai-arsenal-audio-PID.wav (macOS)"]
    LEG -->|"AppStorage::new"| SJ & MJ & HJ & NJ
    SJ -.->|"parse fail"| QJ
    MJ -.->|"parse fail"| QJ
```

### Deployment / build architecture

```mermaid
flowchart LR
    DEV["Developer machine"] -->|"npm run tauri:dev"| VITE["Vite dev server :1420 (strictPort)"]
    DEV -->|"npm run build = tsc + vite build"| DIST["dist/"]
    DIST -->|"frontendDist"| TB["tauri build"]
    TB --> APPB[".app / .exe / installers<br/>(bundle targets: all)"]
    GH["GitHub Actions (push/PR to main)<br/>macos-latest + windows-latest"] -->|"npm ci, npm test, npm run build,<br/>cargo test --lib, tauri build --no-bundle"| ART["Binary built, not published"]
```

No release, signing, notarization, or updater configuration exists (OBSERVED absence in `tauri.conf.json` and workflows) — EXT-028.

---

## A7. Critical Execution Flows

### Flow 1 — App launch
1. `main.rs::main` → `lib.rs::run` registers plugins (single-instance first; second launch → `show_flyout`).
2. `setup`: macOS `ActivationPolicy::Accessory` + Edit submenu → `AppStorage::new(app_data_dir)` (creates dir, legacy migration, stale tmp cleanup) → `AppState::new` loads settings/manual/history (computes burn rates), collects CLI diagnostics **synchronously**, loads reminder state, **upgrades Claude bridge file if outdated**, checks bridge presence.
3. Registers notification action type, builds tray menu (initial checkbox state from settings), tray icon (`render_quota_tray_icon(None,…)` → "--"), window event handlers, global shortcut (failure ignored).
4. If not `--minimized` → `show_flyout`. `spawn_background_poller` → watcher task + immediate `poll_once`.
5. Webview: `App` mounts, `getDashboardState()` + `listen(state-updated)` + `isWindowVisible()` to gate the clock.

### Flow 2 — Background poll → UI (see sequence diagram above)
- **Source:** `monitor.rs::spawn_background_poller` loop; interval = `settings.poll_interval_secs.max(15)`, sleep sliced ≤120 s against a wall-clock deadline, early wake on `poll_trigger`.
- **Failure handling:** each provider converts its own failures into a `status:"error"` snapshot with `badge` (`OFFLINE`, `TIMEOUT`, `ERROR`, `PARSE ERR`, `NOT FOUND`, `NOT INSTALLED`). Codex timeout also tears down the persistent connection.
- **Ordering:** `revision` increments in `apply_snapshots`; `App.applyPayload` ignores `revision <= current` (strictly, equal revisions with `revision > 0` are dropped).

### Flow 3 — Claude prompt → live Claude quota (fast path)
User runs a prompt in Claude Code → statusline-toolkit invokes `ai_arsenal_bridge.py::segment` → atomic write of telemetry JSON → `notify` event (Create/Modify data/name) filtered by file name → `mpsc` → 250 ms drain → signature (mtime,len) compare → ≥1 s spacing → `poll_single_provider("claude")` (shares `poll_lock` with full polls) → `apply_snapshots(…, Some("claude"))` processes history/alerts for Claude only → emit.

### Flow 4 — User edits a manual service value (slidebar)
`ArsenalSlidebar` pointer/keys/wheel → `onChange` (draft value in `ManualServicesTab.draftValues`) → `onCommit` (pointer-up immediately; wheel/keys debounced 180 ms) → `api.updateManualServiceValue` → `lib.rs::update_manual_service_value`: reject non-finite → `write_lock` → clone list, clamp → `save_manual_services_async` (fsync + `.bak`) → commit to `SharedInner`, `revision++` → `check_manual_service_alert` → payload returned → `applyPayload` → draft cleared if unchanged.

### Flow 5 — Change a setting
*Since Phase 1:* `SettingsTab.patch(partial)` sends **only the changed fields** → `api.patchSettings` → `patch_settings` → `commit_settings`: `write_lock` → read current settings → `merge_settings_patch` (unknown key / wrong type → **Err**) → `clean_settings` → if hotkey changed, register first (rollback on failure → **Err**) → save → commit → if CLI paths changed: invalidate cache + recompute diagnostics → tray refresh → `poll_trigger` if interval/paths/reminder activation changed → payload. `runPayloadAction` resolves `false` on error and `SettingsTab` then skips its success toast.
*At baseline (`9abca88`):* the UI sent a full object built from props to `update_settings`, and a success toast replaced the error toast after a failure. Both were remediated in Phase 1 (EXT-001, EXT-002); `update_settings` still exists and takes the same path with a full replacement.

### Flow 6 — Reset reminder
`apply_snapshots` → `evaluate_reset_reminders(fresh, settings, now, &mut reset_reminders_sent)`: prune entries >24 h past reset; if notifications+reminders on, `collect_expiring_quotas` (long windows, ≥ `reset_reminder_min_remaining_pct`, within 24 h, milestone 24 or 12…1) → fire when new cycle (|Δreset| > 30 min) or strictly closer milestone → persist tracker → `build_reset_reminder_notification` → grouped notification + highest-priority cue.

### Flow 7 — Backup import
File input → `file.text()` → `import_backup_json`: parse → version must be 1 → sanitize (dedupe/regenerate ids, clamp) → `write_lock` → hotkey swap (on failure keep previous hotkey) → save settings → save services (on failure **rollback settings file** to previous) → commit, prune manual alert keys → diagnostics/tray/repoll → payload. History and reminder state are **not** part of backups (OBSERVED).

### Flow 8 — Quit
Tray "Quit" or `quit_app` → `cleanup_sound` → `shutdown_codex_client().await` (kills child) → `app.exit(0)` → `RunEvent::Exit` → `cleanup_sound` + `shutdown_codex_client_sync` (`try_lock`; skipped if lock busy — EXT-017).

**Authorization:** not applicable — single local user; no authn/authz layer exists (OBSERVED). OS-level permissions (notifications, login items) are requested by the OS/plugins.

---

## A8. Data and State Architecture

### Data models (Rust `models.rs`, mirrored by hand in `src/types.ts`)
`QuotaBucket{id,name,description,window,remaining_fraction,reset_time,expired}` ⊂ `QuotaGroup` ⊂ `ProviderSnapshot{id,name,kind,status,badge,source_label,error,description,accent_color,groups,metrics,daily_activity,updated_at}`; `ManualService` / `ManualServiceInput`; `HistorySample{timestamp,bucket_id,remaining_fraction}`; `BurnRateStats`; `ExpiringQuotaInfo`; `ResetReminderState`; `AppSettings` (15 fields, several `#[serde(default)]`); `BackupPayload{version:1,…}`; `CliDiagnostic`; `DashboardPayload` (IPC aggregate). Serialization: `camelCase`. Enumerations are **strings** (`status`, `unit`, `display_mode`, `theme`, `notification_sound_style`, `tray_metric`) validated only in `clean_settings`/sanitizers.

### Sources of truth

| Data | Source of truth | Copies / mirrors | Notes |
| :--- | :--- | :--- | :--- |
| Settings | `SharedInner.settings` (persisted `settings.json`) | Webview `data.settings`; SettingsTab local drafts; tray `CheckMenuItem` state; `TRAY_CACHE` | Full-object overwrite from webview (EXT-002) |
| Manual services | `SharedInner.manual_services` (`manual_services.json`) | Webview + `draftValues` during drag | Server-side per-id updates |
| Provider snapshots | `SharedInner.providers` (memory only) | Webview | Rebuilt every poll; lost on restart |
| History | `SharedInner.history` (`history.json`) | `cached_burn_rates` (derived) | Burn rates recomputed only when history changes |
| Reminder dedup | `SharedInner.reset_reminders_sent` (`notification_state.json`) | — | Persisted |
| Threshold alert dedup | `SharedInner.alert_levels_sent` | — | **Memory only** (EXT-015) |
| Autostart | OS login item | `autostart_enabled_cache`, tray checkbox | Re-synced on flyout open |
| Claude bridge installed | File existence | `claude_bridge_installed_cache` | Cache set on toggle; not re-checked later |
| HUD density | Webview `localStorage` `arsenal:hud-density` | — | UI-only, per webview profile |
| Expiring quotas | Derived at `build_payload` time from `providers` + now | Frontend recomputes "long window"/urgency separately (EXT-004) | Time-dependent content under an unchanged revision |

### Persistence mechanism (`storage.rs`)
- **Write:** serialize → unique sibling temp `.{name}.{pid}.{uuid}.tmp` → `write_all` → `sync_all` → (settings/manual only) copy current file to `.bak` via temp + fsync + rename → `rename(tmp, target)` with 4 attempts (15/30/45 ms backoff for Windows locks). All writes serialized by `io_state` std mutex **inside** `spawn_blocking`.
- **Read:** parse; on failure settings/manual files are **moved** to `*.corrupt.<ts>.json`, history/reminder files are **deleted**; then `.bak` fallback; then `Default`.
- **History recording:** per bucket, record when |Δ| ≥ 0.0005 or ≥ 300 s since last sample; prune > 7 days; cap 1000 samples per bucket (newest kept). Burn rate: last 3 h, ignore upward jumps > 3 pp (resets), `%/h = drop/elapsed`; ETA if > 0.15 %/h; sparkline = ≤24 points from last 24 h.
- **History write ordering:** `AtomicU64` sequence; `save_history`/`clear_history` skip when `rev < last_history_rev`.
- **Transaction boundaries:** one file per operation; `import_backup_json` is the only two-file operation, with best-effort compensating rollback of `settings.json`.
- **Migration strategy:** additive `#[serde(default)]` fields; backup `version == 1` gate; one-time copy from legacy dir `com.aiarsenal.app` (EXT-021). No schema version inside `settings.json`/`history.json`. Missing non-defaulted fields (e.g. `tray_metric`, `pin_window`, `poll_interval_secs`) cause parse failure → quarantine → `.bak`/defaults (INFERRED from serde semantics).
- **Data lifecycle:** history ≤ 7 d (effectively ≤ ~3.5 d for steady buckets at 300 s heartbeat because of the 1000 cap — EXT-013); reminder entries pruned 24 h after reset; JSONL cache entries dropped when files age out of the 7 d+1 h scan window; macOS sound temp file removed on exit.

### Consistency assumptions
- Bucket ids are treated as **globally unique across providers** (history, burn rates, alert dedup, reminder dedup, tray metric, UI maps) — not enforced (EXT-012).
- `revision` is monotonic within a process; the webview assumes a payload with equal revision has equal content (not strictly true for time-derived `expiringQuotas`, INFERRED minor).

---

## A9. Architectural Invariants

| # | Invariant | Type | Enforcement / evidence |
| :--- | :--- | :--- | :--- |
| I-1 | Persist before commit: in-memory settings/manual state only change after a successful disk write | Enforced | `lib.rs` command handlers (`save_*_async(...).await?` before `guard.* =`) |
| I-2 | User mutations are serialized | Enforced | `AppState.write_lock` in all mutating commands and tray toggles |
| I-3 | At most one poll runs at a time | Enforced | `AppState.poll_lock` in `poll_once`, `poll_single_provider` |
| I-4 | A stale history write never overwrites a newer clear | Enforced + tested | `storage::save_history` rev check; test `stale_history_revision_write_is_skipped_after_newer_clear` |
| I-5 | Corrupt user files are quarantined, never silently lost; `.bak` never overwritten by corrupt bytes | Enforced + tested | `load_json_with_recovery`; test `corrupt_primary_recovers_from_backup_and_quarantines_corrupt_copy` |
| I-6 | All webview inputs are clamped/whitelisted in Rust | Enforced + tested (sanitizers) | `clean_settings`, `sanitize_*`; 4 tests in `lib.rs::tests` |
| I-7 | `critical_threshold_pct ≤ warn_threshold_pct` | Enforced | `clean_settings` |
| I-8 | Reset reminder fires once per milestone (24, 12, 11…1) per reset cycle, tolerant to ±30 min jitter | Enforced + tested | `evaluate_reset_reminders`; 5 tests |
| I-9 | 5-hour windows never produce reset reminders | Enforced + tested | `is_long_reset_window`; test `ignores_5h_windows_and_zero_remaining_usage` |
| I-10 | Tray tooltip ≤ 127 UTF-16 units | Enforced + tested | `truncate_utf16`; test `tray_tooltip_respects_windows_127_utf16_limit` |
| I-11 | Webview never regresses to an older payload | Enforced (client) | `App.applyPayload` revision gate |
| I-12 | At most one sound plays; newest request supersedes | Enforced | `sound_worker` single slot + `stop_sound` |
| I-13 | No orphan `codex app-server` after exit | Partially enforced | `shutdown_codex_client*`, `kill_on_drop`, `Drop`; sync path uses `try_lock` (EXT-017) |
| I-14 | Live alerts/history only act on freshly fetched providers | Enforced | `apply_snapshots(refreshed_provider_id)` filtering |
| I-15 | Bucket ids unique across all providers | **Desired, unenforced** | Inferred from keying (EXT-012) |
| I-16 | UI health/alert colors reflect user thresholds | **Desired, unenforced** | Hardcoded constants (EXT-003) |
| I-17 | A user-visible error is never replaced by a success message for the same action | Enforced + tested in Settings since Phase 1 (violated at baseline) | `runPayloadAction` returns `boolean`; `src/App.settings.test.tsx` (EXT-001). manual-service editor covered too (EXT-030) |
| I-18 | TS types equal Rust DTOs | **Desired, unenforced** | Manual mirror (EXT-006) |
| I-19 | A settings write changes only the fields its caller sent | Enforced + tested for the UI path since Phase 1 | `patch_settings` → `merge_settings_patch` under `write_lock`; 5 Rust + 3 UI tests (EXT-002). `update_settings` and backup import remain full replacements by design |

No business requirements document exists; invariants I-1…I-14 are recovered from code and tests, not from stated requirements.

---

## A10. Resource and Failure Analysis

**Nothing in this section was measured during the audit** unless stated; all resource statements are INFERRED from code.

| Resource | Behavior (INFERRED) | Risk |
| :--- | :--- | :--- |
| CPU (idle) | Poll loop wakes at ≤120 s slices; each poll spawns `agy`, one Codex RPC, a recursive `~/.claude/projects` directory walk + `stat` of every `.jsonl`, CLI diagnostics `stat`s, and possibly a history JSON rewrite. Webview 1 s clock paused when hidden. | Walk cost scales with number of Claude project files (UNKNOWN size). |
| Memory | Persistent Codex child process for app lifetime; in-memory history (≤1000 samples × buckets) cloned on each history save; JSONL cache of deduped turns for 7 d. | Codex child RSS UNKNOWN (MEASURE). |
| Storage | `history.json` whole-file rewrite + fsync whenever any bucket changes or heartbeat (≥300 s) is due. | Write amplification; size bounded by cap (EXT-013). |
| Network | None from this app directly; providers' CLIs may use network (outside scope). | — |
| Concurrency | Full poll holds `poll_lock` up to max(agy 15 s, codex 12 s); Claude fast path waits behind it (EXT-018). `inner` mutex held briefly; disk I/O off-lock. | Latency, not deadlock (INFERRED). |

**Failure domains / single points of failure:**
- `SharedInner` mutex — all state; a panic while holding it would poison nothing (tokio mutex) but `panic = "abort"` in release kills the app (OBSERVED `[profile.release] panic = "abort"`).
- App data dir resolution — `expect` panics at startup.
- External CLIs — isolated per provider; failure yields error snapshot.
- Statusline bridge — depends on an undocumented third-party loader; silent no-data if absent (EXT-016).
- File watcher — silent exit on setup failure; Claude then updates only on regular polls.
- Notifications — delivery failure ignored for automatic alerts (EXT-008).

**Recovery limitations:** no logs (EXT-008); no self-healing for watcher; provider snapshots not persisted (UI shows "Connecting…" until first poll); threshold-alert dedup lost on restart (EXT-015).

---

## A11. Architectural Drift

Detailed findings live in [EXTERNALITIES.md](EXTERNALITIES.md); summary:

| Drift | Evidence | EXT |
| :--- | :--- | :--- |
| Policy constants scattered across Rust and TS (health colors, thresholds, urgency %) | `tray_icon.rs` 50/20, `format.ts::getHealthColor`, `ArsenalSlidebar` 0.2/0.35, `TacticalAdvisor` 0.22/0.45/10, `ResetHorizon` 10 | EXT-003 |
| Divergent "long window" definitions | `monitor.rs::is_long_reset_window` vs `ResetHorizon.tsx` `isLong` | EXT-004 |
| Provider identity hardcoded in ≥7 places despite plug-in trait | `short_provider_name`, `shortProviderLabel`, `shortName`, inline maps, `providerIcon`, tray metric ids, `lowest_<id>` | EXT-005 |
| Duplicated contracts TS↔Rust | `types.ts`, `App.tsx::DEFAULT_SETTINGS`, `demoData.ts` settings vs `models.rs` | EXT-006 |
| Duplicated forecasting logic | `storage::compute_burn_rates` ETA vs `Sparkline` / `BucketCard` recomputation | EXT-023 |
| Low-cohesion modules | `lib.rs` (host + commands + validation + 3 copy-paste tray toggles); analytics inside `storage.rs` | EXT-024 |
| Inconsistent error handling | Backend returns errors; frontend masks them; automatic paths discard with `let _ =` | EXT-001, EXT-008 |
| Documentation drift | README performance/extensibility claims; code comments | EXT-009, EXT-029 |

No circular module dependencies were found (OBSERVED: Rust modules form a DAG rooted at `lib.rs`; `monitor` ↔ `providers::claude` is one-directional).

---

## A12. Architecture Maintenance Contract

Update this document **in the same change** when any of the following occur:
- A `SYS-*` boundary changes (new module, moved responsibility, new thread/task, new lock).
- An IPC command or event is added/removed/renamed (`lib.rs::generate_handler!`, `EVENT_*`).
- A persisted file, field, default, or recovery behavior changes (`storage.rs`, `models.rs`).
- An external interface/contract changes (CLI args, RPC method, file paths under `~/.claude`).
- A Tauri capability/permission, CSP, or bundle setting changes.
- An invariant in [A9](#a9-architectural-invariants) is added, enforced, or intentionally relaxed.

**Checklist for coding agents:**
- [ ] Re-read [A5](#a5-subsystem-registry) for the touched subsystem; update paths/symbols if renamed.
- [ ] Never reuse a retired `SYS-*` id; mark retired subsystems "RETIRED (commit)".
- [ ] Update diagrams only to reflect implemented code; label proposals as "Recommended".
- [ ] Update feature links in [FEATURES.md](FEATURES.md) and finding status in [EXTERNALITIES.md](EXTERNALITIES.md).
- [ ] Record the new baseline commit and date in the header table.
- [ ] Re-run: `npx vitest run`, `npx tsc --noEmit`, `cd src-tauri && cargo test --lib` and record results.

### Recommended future architecture (NOT implemented — recommendations only)
1. Single source for policy constants (thresholds, health bands, long-window rule) defined in Rust and delivered in `DashboardPayload`, or generated into TS.
2. Provider metadata (`short_name`, icon key, accent, tray-metric options) declared by each `UsageProvider` and shipped in the payload.
3. Generated TS bindings from Rust DTOs (e.g. a type-export crate) to remove manual mirroring.
4. Partial-update settings command (`patch_settings`) to remove full-object lost updates.
5. Split `lib.rs` into `host`, `commands`, `validation`; move burn-rate analytics out of `storage`.
6. Minimal structured logging to a rotating file in app data.
