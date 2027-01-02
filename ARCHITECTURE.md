# AI Arsenal — Recovered Architecture

> **Document type:** Recovered architecture (Phase 0 re-baseline). Describes the system **as implemented** at the baseline below, not as intended.
> **Companion documents:** [FEATURES.md](FEATURES.md) (`FEAT-*`) · [EXTERNALITIES.md](EXTERNALITIES.md) (`EXT-*`).
> **Authoritative for:** `SYS-*` subsystems, flows, sources of truth, invariants, runtime and failure behaviour.

| Field | Value |
| :--- | :--- |
| Repository | `ai-arsenal` (GitHub `origin`) |
| Baseline commit | `429030f` ("Fit the app to the GNOME desktop on Linux"), branch `main` |
| Baseline check | `git fetch` run first; local `main` = `origin/main` (0 ahead / 0 behind); clean tree |
| Investigation date | 2027-01-02 |
| History | 34 commits, all 2026-12-26…2026-12-29; 0 tags |
| Source size | ~27 k lines excluding lockfiles and `styles.css` (Rust ~12.2 k, TS/TSX ~12.9 k) |

**Why a re-baseline:** an earlier Phase 0 audit and Phase 1 fix were made against a stale local clone at `9abca88`, 16 commits behind `origin/main`. That work (branch `phase-1-feedback-settings-integrity`, PR #1) was closed unmerged. **Nothing from it is in `main`.** This document was recovered from scratch at `429030f`. `SYS-*` and `FEAT-*` ids were renumbered. `EXT-001…030` keep their original meaning (see EXTERNALITIES).

## Evidence labels

`VERIFIED` reproducible evidence within stated scope · `OBSERVED` seen directly in the repository · `INFERRED` reasonable conclusion from indirect evidence · `SUSPECTED` possible issue needing investigation · `UNKNOWN` insufficient evidence · `CONTRADICTED` evidence conflicts with an existing claim.

## Method and coverage

- Every Rust and TS/TSX source file, manifest, Tauri config, capability file, CI workflow, and script was read line by line. The reading was split across five read-only reviewers by area: host/commands, monitor/storage/sound, providers, frontend shell, and UI components/CI. Their reports were merged here.
- The author re-read the code for every P1/P2 claim before recording it. Line numbers are as of `429030f`.
- `styles.css` (4545 lines) and binary assets were covered only by a reference scan, not a full read.
- The `tauri-plugin-notification` 2.8.1 source in the local cargo registry was read to confirm how it reports delivery results.

### Checks executed at baseline `429030f` (macOS host)

| Check | Result | Class |
| :--- | :--- | :--- |
| `npx vitest run` | 2 files, **16/16 passed** (`format.test.ts` 12, `quickLog.test.ts` 4) | VERIFIED |
| `npx tsc --noEmit` | exit 0 | VERIFIED |
| `npm run build` | success; JS 422.7 kB (123.3 kB gzip); demo fixture strings present in bundle | VERIFIED |
| `cargo test --lib --offline` | **64 passed, 0 failed, 3 ignored** (live provider tests); Linux-only and Windows-only tests not compiled on macOS | VERIFIED |
| `cargo check --offline --lib` | 0 warnings | VERIFIED |
| `cargo clippy --offline --lib` | 5 lints: complex type, same-type cast, `sort_by_key`, collapsible `if`, `&PathBuf` | VERIFIED |
| IPC registry cross-check (script) | 37 `#[tauri::command]`, 37 in `generate_handler!`, 37 invoked from `src/api.ts`, no mismatch | VERIFIED |
| `let _ =` count (grep) | 158 across `src-tauri/src` | VERIFIED |

The sections below describe `429030f`. The deltas that follow list what later phases changed.

### Phase 1 delta (commit `4a0d73a`, merged to `main` in `9486ec1`)

| Change | Detail |
| :--- | :--- |
| New IPC command | `patch_settings(patch)`, giving **38 commands** (37 at baseline). `update_settings` is kept but has no UI caller. |
| Settings write path | `commit_settings` reads the current settings under `write_lock`, then `merge_settings_patch` (only the sent fields; unknown keys, bad types and `*ApiKey` rejected), then the same clean/hotkey/save/commit path as before. |
| UI contract | `App.handlePatchSettings` and all action handlers resolve `boolean`; success toasts are gated on it. The Vault editor closes only after a successful save. |
| Invariants | I-15 and I-16 are enforced and tested (`src/App.feedback.test.tsx`, `lib.rs` `settings_patch_*`). |
| Checks after the change | Vitest 33/33 · `tsc` clean · build OK · `cargo test` 69 passed / 3 ignored · `cargo check` 0 warnings · clippy 5 (unchanged) |

### Phase 2 delta (commit `1b42733` on branch `phase-2-secret-backup-integrity`, not yet merged to `main`)

| Change | Detail |
| :--- | :--- |
| Backup import (SYS-014) | `sanitize_backup_payload` clears `deepseekApiKey`/`openrouterApiKey`; `apply_backup` always keeps the current keys. The preview's "Backups never contain keys" comment now holds (EXT-033). |
| Import undo (SYS-014) | `import_backup_json` and `undo_backup_import` hold `write_lock` for the whole operation, and `apply_backup` expects the caller to hold it. `check_import_undo` compares both the Vault and the settings with what was imported. The record is cleared only after a successful undo. `ImportUndo` gains `imported_settings` (EXT-034). |
| Key purge (SYS-012) | `split_pending_key_deletes` keeps the keys of cards held in `import_undo` past the grace period; they go at the next purge after the undo is gone, or at the next start (EXT-034). |
| Repair (SYS-013) | Repair saves go through `save_repaired` (no `.bak` rotation). `merge_readable_settings` falls back to `.bak` per field. **I-6 now holds** in the repair paths (EXT-035). |
| Vault keys (SYS-011, 012) | `set_manual_api_key`: look up the card under `write_lock` → store → save, removing a newly stored key if the save fails. `upsert_manual_service`: save, then delete the key (EXT-043). |
| Windows key file (SYS-012) | `replace_key_file` retries the rename and never deletes the old file first (EXT-052). |
| Checks after the change | `cargo test` 75 passed / 3 ignored · `cargo check` 0 warnings · clippy 5 (unchanged) · Vitest 33/33 · `tsc` clean · build OK |

**Not executed:** `tauri build`, `npm audit` (network), live `--ignored` tests (real accounts/CLIs), `scripts/*` (overwrite tracked assets or install software), the running app, and Linux or Windows builds. **Side effects:** the git-ignored `dist/` and `src-tauri/target/` were rebuilt. No tracked file was changed by the checks.

---

## A1. System overview

AI Arsenal is a single-user desktop utility that lives in the macOS menu bar, the Windows tray, or the Linux tray. It shows how much AI quota or credit the user has left across:

- **Live providers,** polled through local tools:
  - Antigravity via `agy usage --json`.
  - OpenAI Codex via a persistent `codex app-server --stdio` JSON-RPC child.
  - Claude Code via `~/.claude` session logs and an optional statusline bridge.
- **Live API balances:** DeepSeek and OpenRouter, fetched over **HTTPS** with user-supplied API keys kept in the OS secret store.
- **The AI Credit Vault:** user-maintained cards for any service, with reset cadences, spend tracking, reminders, and optional per-card API balance sync.

**Runtime shape.**
- **Rust (Tauri v2 core)** owns all state, persistence, OS integration, polling, alerts, and network calls.
- **React 19 webview** is a projection. It calls 37 IPC commands and listens to two events (`arsenal://state-updated`, `arsenal://visibility`). It gates payloads on a monotonic `revision`.

```mermaid
flowchart LR
  subgraph OS["Operating system"]
    Tray["Tray / menu bar"]
    Notif["Notification center"]
    Keys["Keychain / DPAPI / Secret Service"]
    Login["Login items"]
  end
  subgraph Core["Rust core (src-tauri)"]
    Host["SYS-001 Host & window"]
    IPC["SYS-002 IPC commands"]
    Mon["SYS-003 Monitor & polling"]
    Alerts["SYS-004 Alerts & reminders"]
    TrayP["SYS-005 Tray presentation"]
    Prov["SYS-006..010 Providers"]
    Vault["SYS-011 Vault domain"]
    Sec["SYS-012 Secret storage"]
    Store["SYS-013 Persistence"]
    Bk["SYS-014 Backup"]
    Snd["SYS-015 Sound"]
  end
  subgraph UI["Webview (src)"]
    Shell["SYS-016 Shell"]
    Live["SYS-017 Live UI"]
    VUI["SYS-018 Vault UI"]
    SUI["SYS-019 Settings UI"]
  end
  subgraph Ext["External"]
    AGY["agy CLI"]
    CDX["codex app-server"]
    CLD["~/.claude files"]
    HTTP["api.deepseek.com / openrouter.ai"]
  end
  Shell <-->|invoke / events| IPC
  IPC --> Mon & Vault & Bk & Sec & Store
  Mon --> Prov --> AGY & CDX & CLD & HTTP
  Mon --> Alerts --> Notif & Snd
  Mon --> TrayP --> Tray
  Vault --> Sec --> Keys
  Host --> Login
  Mon & Vault & Bk --> Store
```

## A2. Subsystem inventory

| ID | Subsystem | Main paths | Cohesion |
| :--- | :--- | :--- | :--- |
| SYS-001 | Host bootstrap, window & platform shell | `lib.rs::run` (2525–3078), positioning (366–531), Windows FFI (119–362), Linux helpers (707–757) | **Low** (EXT-024) |
| SYS-002 | IPC command layer & input sanitizers | `lib.rs` commands (562–2515), sanitizers (884–1111), backup helpers (1962–2290) | **Low** (EXT-024) |
| SYS-003 | Monitor core & polling | `monitor.rs::{AppState, SharedInner, spawn_background_poller, poll_once_inner, refresh_provider, finish_refresh, poll_single_provider}` | **Low** — 3326 LOC mixing domains |
| SYS-004 | Alerts, reminders & silencing | `monitor.rs::{next_alert_level, evaluate_reset_reminders_for_items, is_alert_silenced, is_in_quiet_hours, dispatch_notification}` | Medium |
| SYS-005 | Tray presentation | `tray_icon.rs`, `monitor.rs::{update_tray_appearance, find_tray_metric, build_menu_bar_title}`, tray menu in `lib.rs` 2637–2940 | Medium |
| SYS-006 | Provider framework & CLI discovery | `providers/mod.rs` | Medium |
| SYS-007 | Antigravity provider | `providers/antigravity.rs` | High |
| SYS-008 | Codex provider | `providers/codex.rs` | High |
| SYS-009 | Claude provider, statusline bridge, JSONL cache, watcher | `providers/claude.rs`, `monitor.rs::spawn_claude_telemetry_watcher` | Medium |
| SYS-010 | Live API balances (network) | `providers/balances.rs` | High |
| SYS-011 | Credit Vault domain | `monitor.rs` 373–575, 1437–1510, 1917–2117; `lib.rs` commands 10–20 | **Low** (spread over 3 files) |
| SYS-012 | Secret storage | `providers/manual_sync.rs` (Keychain, DPAPI, cache), `providers/linux_secrets.rs` | Medium |
| SYS-013 | Persistence, history & analytics | `storage.rs` | Medium (analytics inside storage) |
| SYS-014 | Backup export/import/preview/undo | `lib.rs::{export_backup_*, preview_backup_json, import_backup_json, undo_backup_import, apply_backup, sanitize_backup_payload}` | Medium |
| SYS-015 | Sound engine | `sound.rs` | High |
| SYS-016 | Frontend shell | `App.tsx`, `api.ts`, `types.ts`, `main.tsx`, `CommandPalette.tsx`, `ErrorBoundary.tsx`, `ClockText.tsx`, `utils/*` | Low (App.tsx 1452 LOC) |
| SYS-017 | Live Quota UI | `LiveProvidersTab.tsx`, `TacticalAdvisor.tsx`, `ResetHorizon.tsx`, `Sparkline.tsx` | Medium |
| SYS-018 | Vault UI | `ManualServicesTab.tsx`, `ArsenalSlidebar.tsx`, `BrandIcons.tsx` | Low (2073 LOC) |
| SYS-019 | Settings UI | `SettingsTab.tsx`, `DualRangeBar.tsx`, `BackupPreviewCard.tsx` | Medium |
| SYS-020 | Demo mode & tooling | `demoData.ts`, `scripts/capture-showcase.mjs`, `scripts/generate-icons.mjs`, `scripts/install-linux.sh` | — |
| SYS-021 | Build, config & CI | `package.json`, `Cargo.toml`, `tauri*.conf.json`, `capabilities/default.json`, `.github/workflows/ci.yml` | — |

## A3. Subsystem detail

### SYS-001 — Host bootstrap, window & platform shell
- **Startup (`run`, `lib.rs:2525`):**
  1. On Linux, set `WEBKIT_DISABLE_DMABUF_RENDERER` if `/proc/driver/nvidia/version` exists and the user has not set it.
  2. Start a custom Tokio runtime (2 workers, 8 blocking threads).
  3. Load plugins: single-instance, notification, autostart (`--minimized`), global-shortcut.
  4. In `setup`:
     - Set up the macOS Edit menu.
     - `AppStorage::new`, which includes the legacy dir migration.
     - `upgrade_bridge_plugin_if_outdated`.
     - `AppState::new`, which migrates plaintext keys, probes the key store, loads every state file and collects CLI diagnostics. **It runs synchronously on the main thread** (EXT-041).
     - Build the tray and menu.
     - Apply window effects and register window events: close hides the window; blur hides it unless pinned, suppressed, or a dialog is open.
     - Register the hotkey. The result is discarded.
     - Show the window, unless started with `--minimized`.
     - Start the poller.
     - Purge deleted-card keys.
- **Exit (`RunEvent::Exit`):** `cleanup_sound`, `flush_jsonl_cache`, `shutdown_codex_client_sync`.
- **Window:** flyout width 440, height presets 540/660/780. It is positioned from the tray rect within the monitor work area, with top/bottom panel detection. Blur-hide has a 260 ms debounce. Mini HUD is 172–310 px (`set_mini_mode`).
- **Platform code:**
  - Windows: DWM dark mode, corners, Acrylic (build ≥22000); WebView2 memory target and suspend; working-set trim; `comdlg32` picker; `ShellExecuteW`.
  - macOS: Accessory activation policy, HudWindow vibrancy, `osascript` pickers, `open`.
  - Linux: zenity/kdialog pickers, `xdg-open`, `gsettings` clock format, a second positioning pass for X11 window managers.
- **6 `unsafe` blocks and ~450 LOC of FFI, untested** (EXT-024).

### SYS-002 — IPC command layer
37 commands, all registered and all invoked (VERIFIED by script):

| Group | Commands |
| :--- | :--- |
| State & polling | `get_dashboard_state`, `refresh_now`, `refresh_provider`, `dismiss_notices`, `get_bucket_history` |
| Settings | `update_settings` (**full replace**), `snooze_alerts`, `set_autostart`, `set_claude_bridge` |
| CLI paths | `validate_cli_path`, `browse_cli_path` |
| Vault | `upsert_manual_service`, `update_manual_service_value`, `renew_manual_service`, `reorder_manual_services`, `delete_manual_service`, `restore_manual_service`, `sync_manual_service_now` |
| Secrets | `set_live_api_key`, `set_manual_api_key` |
| Backup | `export_backup_json`, `export_backup_to_downloads`, `browse_backup_json`, `preview_backup_json`, `import_backup_json`, `undo_backup_import` |
| History | `clear_usage_history`, `restore_usage_history` |
| Alerts | `play_test_sound`, `send_test_notification` |
| Window | `is_window_visible`, `set_window_theme`, `set_mini_mode`, `set_blur_hide_suppressed`, `hide_window`, `quit_app`, `open_external_url` |

- **Write discipline:** 11 commands take `write_lock`, persist, and only then commit to `SharedInner` and bump `revision`. The rest are read-only, OS-only, or take the lock inside helpers.
- **Sanitizers:** `clean_settings`, `is_safe_http_url`, `sanitize_dashboard_url`, `sanitize_lead_hours`, `sanitize_reset_at`, `sanitize_cadence`, `sanitize_api_provider`, `sanitize_unit`, `sanitize_display_mode`, `sanitize_bounds`, `sanitize_backup_payload`.
- **Validation gaps** (EXT-044):
  - `clean_settings` does not validate `tray_metric`, `snooze_until`, `muted_reset_cycles`, or the shortcut format.
  - `restore_manual_service` bypasses every sanitizer.

### SYS-003 — Monitor core & polling
- **State:** `AppState { inner: Mutex<SharedInner>, … }` holds these locks and signals:
  - `write_lock`: user/Vault read-modify-persist.
  - `poll_lock`: full-poll single flight.
  - `provider_locks`: one per live provider, held from fetch to commit.
  - `commit_lock`: history, reminder and snapshot commits.
  - `alert_save_lock`.
  - `Notify`s `poll_trigger` and `watcher_trigger`.
  - Atomics `window_visible`, `pending_ui_sync`, `dialog_open`, `suspend_gen`.
- **Scheduler (`spawn_background_poller`, monitor.rs:2426):**
  - The interval is `poll_interval_secs` (default 60, clamped 15–3600).
  - It doubles (cap 600 s) only when smart polling is on, the window is hidden, and the fleet is "calm": no bucket ≤ warn % and none resetting within 2 h.
  - The loop sleeps in ≤120 s slices and wakes early on `poll_trigger`.
- **Full poll (`poll_once_inner`):**
  - Skips hidden providers, and providers in failure backoff (≥2 failures, doubling to `max(base,600)`; background and hidden only).
  - Fetches the visible live providers concurrently in a `JoinSet`.
  - Fetches API balances concurrently, **with no backoff** (EXT-031).
  - After each provider, emits a partial update if the window is visible.
  - Runs diagnostics while any provider is not ok, then `finish_refresh`.
  - Then spawns linked-Vault API syncs (EXT-036).
- **Single-provider path (`poll_single_provider`):** used by the Claude watcher, `refresh_provider`, and the bridge toggle. It takes no `poll_lock`.
- **Merge:** a failed fetch keeps the last good groups, metrics, tokens and `last_ok_at`, and marks passed buckets `expired`.
- **`finish_refresh`:**
  1. Applies due Vault auto-resets under `write_lock`.
  2. Under `commit_lock`, and inside `inner`: bumps `revision`; sets `last_poll_at`, even for single-provider refreshes (EXT-046); records history for fresh ids only; evaluates alerts, reminders and check-ins.
  3. Saves history, reminder state, check-ins and the snapshot.
  4. Outside `commit_lock`: saves alert levels, updates the tray, plays one sound (highest priority), sends the notifications, and emits or marks `pending_ui_sync`.

### SYS-004 — Alerts, reminders & silencing
- **Threshold alerts** (`next_alert_level`):
  - Critical fires when remaining ≤ critical %; Low fires when remaining ≤ warn %.
  - The level resets once remaining > warn + 5.
  - "Quota back" fires when remaining ≥ 80 % or the reset has passed.
  - Levels persist in `alert_levels.json`. Prepaid and unknown buckets are skipped.
- **Reset reminders:**
  - Live long windows (weekly/monthly) at the 24 h and 12 h milestones, then hourly. Vault items get a lead of 24/48/72 h.
  - Reminders fire only while remaining ≥ `reset_reminder_min_remaining_pct`.
  - Each milestone fires once per cycle, with ±30 min jitter tolerance. State lives in `notification_state.json`.
- **Vault alerts:** low-balance alerts fire only on edit or sync (`check_manual_service_alert`). Stale check-in nudges persist in `stale_checkins.json`.
- **Silencing:** the notifications master toggle, `snooze_until`, or quiet hours (local time, wraps midnight; start == end means off). Muting works per provider or per reset cycle (±30 min). Muted items are still listed but never fire.
- **Delivery:** `dispatch_notification` uses `tauri-plugin-notification`. **Plugin 2.8.1 spawns delivery and discards the result**, so permission denial is invisible (EXT-037, OBSERVED in the dependency source).

### SYS-005 — Tray presentation
- `render_quota_tray_icon(fraction, is_error, has_reset_alert, warn, crit)` draws a 64×64 RGBA ring with a 5×7 bitmap font. **Its colour follows the user's thresholds** (EXT-003 tray part fixed).
- The macOS/Linux title is `lowest_pct` or a multi-provider summary; the default is `icon_only` on Windows.
- The tooltip is truncated to 127 UTF-16 units. Menu text and check states are cached in `TrayRenderCache`.
- **Tray menu:** summary, reset watch, Open, Refresh, Notifications/Sound/Reset Reminders/Snooze 2h checkboxes, Autostart, Quit (Linux puts Open first). The three boolean toggles are near-identical blocks that **return silently when the save fails** (EXT-008, EXT-024).

### SYS-006 — Provider framework & CLI discovery
- `UsageProvider { id(), fetch(&AppSettings) }` is implemented by 3 providers, hardcoded in `build_live_providers`. Balances use a separate path (EXT-005).
- **`resolve_cli_binary` order:**
  1. The override, tilde-expanded and never validated.
  2. The cache, re-checked with `stat`.
  3. Per-OS candidates.
  4. An augmented `PATH`: `~/.local/bin`, cargo, npm-global, volta, bun, asdf, mise, nvm, Homebrew.
  5. A forced rebuild, then the bare name.
- On Windows, `.cmd`/`.bat` files run through `cmd.exe /D /C`, and children get no `PATH` augmentation (EXT-025, EXT-040).

### SYS-007 — Antigravity
- Runs `agy usage --json` per poll with a 15 s timeout and `kill_on_drop`.
- Parses JSON from the first `{`, falling back to TSV in `response` (EXT-012).
- A missing or non-finite fraction is marked `unknown`. Raw stdout/stderr go into `error`, unbounded.

### SYS-008 — Codex
- A persistent `codex app-server --stdio` child in the `CODEX_CONN` static, speaking NDJSON JSON-RPC: `initialize` (hardcoded `version:"0.1.0"`), then `initialized`, then `account/rateLimits/read`.
- 12 s timeouts, with one reconnect on error.
- Windows: 240–360 min is labelled "5h" (EXT-051).
- `usedPercent:i32` is required, so a float or null fails the whole payload.
- The child stays alive while Codex is hidden (EXT-017).

### SYS-009 — Claude
- **Local logs:** an incremental, byte-offset scan of `~/.claude/projects/**/*.jsonl` modified in the last 7 d + 1 h.
  - Streaming chunks are deduplicated per file by `message.id`. Reads can use up to 4 threads.
  - A directory-mtime fast path can skip work (EXT-050). The cache is `~/.cache/ai-arsenal/claude_jsonl_cache.json` (Unix, including macOS) or `%LOCALAPPDATA%\com.aiarsenal.monitor\…`, written at most once a minute and on exit.
- **Statusline bridge:**
  - `~/.claude/statusline-plugins/ai_arsenal_bridge.py` is loaded by the third-party `statusline-toolkit`. It writes `~/.claude/ai-arsenal-claude-telemetry.json` with `rate_limits.five_hour/seven_day`.
  - The file is rewritten on every startup whenever its content differs (EXT-016).
  - Toolkit presence is inferred from `statusLine.command` in `~/.claude/settings.json`.
- **Freshness:** readings under 15 min are labelled LIVE QUOTA, then "SEEN n AGO" or LAST KNOWN. **Stale readings still drive alerts, reminders and the tray** (EXT-027).
- **Watcher:** `notify` on `~/.claude`, filtered to the telemetry file, 250 ms debounce plus ≥1 s spacing, then `poll_single_provider("claude")`. If `~/.claude` is missing it re-checks every 60 s.
- `CLAUDE_CONFIG_DIR` is not honoured (EXT-050).

### SYS-010 — Live API balances (outbound network)
- `GET https://api.deepseek.com/user/balance` → `deepseek-api`. The gauge is scaled against a persisted per-currency peak (`balance_peaks.json`).
- `GET https://openrouter.ai/api/v1/credits` → `openrouter-api`.
- A shared `reqwest` client: 10 s timeout, UA `AI-Arsenal/0.1`, **no retry, no backoff**. Keys go in a bearer header only.
- The call runs on every poll when a key exists (EXT-031). A second, divergent client for the same endpoints lives in `manual_sync.rs` (EXT-032).

### SYS-011 — Credit Vault domain
- **Cards** (`ManualService`, 30 fields) carry: unit, display mode, current/max, reset cadence and anchor day, `reset_at`/`next_reset_at` (always written equal but read in opposite order, EXT-045), reminder lead, check-in days, low-balance %, optional `api_provider` with a key.
- **Operations:** auto-reset by cadence, `renew_service`, monthly spend accounting (currency-aware), delete with undo (`restore_manual_service`), and a 60 s key-delete grace (`pending_key_deletes.json`).
- **Linked API sync:** runs after every full poll. **Each sync rewrites `manual_services.json` plus its `.bak`** (EXT-036).

### SYS-012 — Secret storage
- **macOS:** Keychain generic password, service `com.aiarsenal.monitor.apikeys`, account = id. Written through `/usr/bin/security -i` with the secret on stdin, with no timeout. Keychain ACL implications are not analysed (EXT-053).
- **Windows:** in-process DPAPI (CurrentUser), `AIAD1`-prefixed blob files under `%LOCALAPPDATA%\com.aiarsenal.monitor\keys\`. Saving can delete the old key before the rename (EXT-052).
- **Linux:** Secret Service over D-Bus, with a fresh thread and connection per call. Timeouts are 4 s for reads and 120 s for writes. A timeout abandons the thread; a locked keyring returns Unavailable (EXT-042).
- **Process cache:** `API_KEY_CACHE` holds plaintext keys in memory for the life of the process.
- **Webview:** never receives keys, only `has*Key` booleans. Keys are sent *to* the core as IPC parameters.

### SYS-013 — Persistence, history & analytics
- **Writer:** `write_json_atomic` writes a unique temp file, fsyncs it, optionally copies `.bak` (copy + fsync + rename), then renames with 4 retries. The parent directory is not fsynced. One `io_state` std mutex serialises all writes.
- **Repair:** on a partly unreadable `settings.json`, readable fields are kept and a `*.corrupt.<ts>` copy is made, **but the re-save overwrites `.bak` with the bad primary** (EXT-035, VERIFIED). Unreadable Vault rows are set aside in `manual_services.rejected.<ts>.json`. Quarantine files are never cleaned up.
- **History:**
  - `history.jsonl` is appended without fsync and compacted by a full atomic rewrite every ≥60 appended samples.
  - Limits: 7 d retention, 3000 samples per bucket, a 300 s heartbeat, and a write only when the change is ≥0.0005.
  - Legacy `history.json` is migrated.
- **Analytics (in storage):** `compute_burn_rates` (24-point sparkline, 3 h burn window, ETA when >0.15 %/h), `bucket_history` (180 points), `downsample_points` (EXT-024).

### SYS-014 — Backup
- **Export:** settings plus Vault cards, with legacy keys nulled. Written to Downloads with a temp file, `sync_all`, then rename (4 retries).
- **Import:**
  1. Limit 5 MB, version 1, ids deduplicated, `has_api_key` forced false.
  2. Snapshot the previous state **outside `write_lock`**.
  3. `apply_backup` (under `write_lock`): re-probes the key store; **keeps incoming plaintext `*_api_key` settings when present** (EXT-033, VERIFIED); swaps the hotkey, silently keeping the old one on failure; saves settings then the Vault, with rollback; schedules key cleanup for cards it dropped (60 s).
- **Preview:** diffs cards by id and settings keys. **It excludes `*ApiKey` fields** (EXT-033).
- **Undo:** in memory only, with no time limit. The record is taken before the checks run (EXT-034).

### SYS-015 — Sound engine
- One `arsenal-sound` worker thread with a single slot and a condvar (the newest request wins). 44.1 kHz PCM16 synthesis of the styles chime/ping/radar plus OS sounds.
- Playback per OS: Windows `PlaySoundW` (system style ignores volume); macOS temp WAV plus `afplay`; Linux `pw-play`, then `paplay`, then `aplay`.
- Failures are silent.

### SYS-016 — Frontend shell
- `App` owns a single `DashboardPayload`.
- **`applyPayload`:** drops payloads whose revision is lower, or equal when > 0. While settings writes are pending, incoming payloads keep the optimistic settings.
- **`handleUpdateSettings`:** an optimistic full-object write. **It resolves `void` and reports errors internally.** On error it refetches and calls raw `setData`, which bypasses the gate (EXT-054).
- `runPayloadAction` returns `boolean`, but most handlers discard it.
- **Toasts:** a single slot (undo 5.5 s, error 5 s, success 3.4 s), so **the last `setToast` wins** (EXT-001).
- **Command palette:** actions, navigation, providers, Vault, themes with live preview, and quick-log (`parseQuickLog`).
- **Keyboard:** mod+K/1/2/3/,/R/P/M/Shift+C, Esc, bare 1–5/0 for filters.
- **Error boundary:** `getDerivedStateFromError` only; no logging.
- **Demo mode:** `?demo=1` without Tauri. It is statically imported and ships in production (EXT-019, VERIFIED).

### SYS-017 — Live Quota UI
- Provider cards (bucket cards, a radial gauge, token breakdown, 7-day activity, 24 h/3 d/7 d bucket history via `get_bucket_history`).
- A stale-data banner, the expiring-reset banner, the Tactical Advisor, the Reset Horizon (7-day log-scale timeline), the pulse strip, and a Vault glance.
- Health colours use the user's warn/crit settings. The advisor and horizon keep their own constants (EXT-003).
- The Hide/Retry/Refresh buttons render for **every** card, including API-balance cards, where they do nothing (EXT-038).

### SYS-018 — Vault UI
- Cards with a Plasma slidebar (24 segments, 180 ms debounced commit, inline spend logging), quick chips, refill/renew, mute cycle, delete (undo toast), and drag or ↑/↓ reorder.
- 10 presets, a drawer editor (reminders, cadence, check-ins, low-balance %, API provider and key), and summary filters.
- **The drawer closes even when the save fails** (EXT-030). There are five different "expiring" definitions (EXT-045).

### SYS-019 — Settings UI
- Three sections:
  - **General:** theme, height, acrylic, pin, smart polling, top-bar mode, tray metric, poll interval, hotkey (pills and recorder), autostart.
  - **Alerts & Sound:** notifications, sound studio, quiet hours, reset reminders, quota-back, thresholds via `DualRangeBar`, snooze, test sound/alert.
  - **CLIs & Data:** provider order/visibility, re-scan, live API keys, the Claude bridge, CLI path validate/browse/save, backup save/copy/import preview, clear history.
- `patch()` sends `{...settings, ...partial}` **built from props** (EXT-002). **Eleven actions show success regardless of the outcome** (EXT-001).

### SYS-020 — Demo mode & tooling
- **`demoData.ts`:** 471 LOC of fixtures with `&theme=` and `&offline=` params.
- **`capture-showcase.mjs`:** builds `dist`, serves it locally, drives headless Chrome on port 9337, and rewrites 10 files in `docs/assets`.
- **`generate-icons.mjs`:** writes `src-tauri/icons/*`.
- **`install-linux.sh`:** `npm ci`, `tauri build`, then installs into `~/.local`; it also has an uninstall path (EXT-049).

### SYS-021 — Build, config & CI
- **Tauri config:** identifier `com.aiarsenal.monitor`, `csp: null` (EXT-011), window `transparent: true`, `minHeight` 480. The macOS config duplicates the window block with `macOSPrivateApi: false` (EXT-047).
- **Capabilities:** `core:default`, window hide/show/set-focus/start-dragging, `event:default`, `notification:default`, `autostart:default`. The last two are unused by the webview (EXT-010).
- **Cargo dependencies:** `reqwest` 0.13; `webview2-com` and `windows-core` (Windows); `secret-service` 5 (Linux). Release profile uses fat LTO and `panic=abort`. The crate types include the mobile `staticlib`/`cdylib` (EXT-020).
- **CI:** macOS and Windows only. Steps: `npm ci`, `npm test`, `npm run build`, `cargo test --lib`, `tauri build --no-bundle`. **No Linux job, no clippy/fmt/eslint gates** (EXT-039). No release pipeline (EXT-028).

## A4. Component interactions

```mermaid
sequenceDiagram
  participant P as Poller (SYS-003)
  participant R as refresh_provider
  participant X as Provider (SYS-007..010)
  participant F as finish_refresh
  participant S as Storage (SYS-013)
  participant A as Alerts (SYS-004)
  participant T as Tray (SYS-005)
  participant W as Webview (SYS-016)
  P->>P: poll_lock
  par each visible live provider
    P->>R: provider_locks[id]
    R->>X: fetch()
    X-->>R: ProviderSnapshot
    R->>R: merge (keep last good)
    R-->>W: partial state-updated (if visible)
  and balances
    P->>X: fetch_optional_api_balances (HTTPS)
  end
  P->>F: fresh_ids
  F->>F: commit_lock + inner: revision++, history, alerts, reminders
  F->>S: history / reminders / snapshot / alert levels
  F->>T: update_tray_appearance
  F->>A: one sound + notifications
  F-->>W: state-updated
  P->>P: spawn linked Vault syncs (each rewrites manual_services.json)
```

## A5. Key flows

### Flow 1 — Launch
`main` → `run` → plugins → `setup`: storage → bridge upgrade → `AppState::new` (key migration, key-store probes, load 9 state files, diagnostics) → tray and menu → window events → hotkey → show or stay hidden → poller → key purge. The first `poll_once` runs at once.

### Flow 2 — Change a setting (today)
1. `SettingsTab.patch(partial)` or an `App` handler builds `{...data.settings, ...partial}`.
2. `handleUpdateSettings` applies it optimistically and calls `update_settings` (full object).
3. The backend takes `write_lock` and runs `clean_settings`. It copies the legacy keys from current state, then registers a changed hotkey (rolling back and returning **Err** on conflict). It saves, commits and bumps `revision`; then reapplies theme and height, invalidates diagnostics if paths changed, updates the tray, and triggers a poll if needed.
4. The webview applies the payload.
5. **On Err:** `handleUpdateSettings` reports the error, refetches, and resolves `void`. The caller then calls `reportSuccess`, which **replaces the error toast** (EXT-001).
6. **Lost update:** a tray toggle or an earlier in-flight write that is missing from the snapshot gets reverted (EXT-002).

### Flow 3 — Claude live update
A prompt in Claude Code triggers the toolkit, which runs the bridge and writes the telemetry JSON. The `notify` event goes through a 250 ms debounce and a ≥1 s gap, then `poll_single_provider("claude")` → `finish_refresh(["claude"])`, which also advances `last_poll_at` (EXT-046).

### Flow 4 — Save an API key
- **Live key:** `set_live_api_key` → `store_api_key` (blocking pool) → under `write_lock`, strip the legacy plaintext key from settings → update the has-key cache → trigger a poll.
- **Per-card key:** `set_manual_api_key` → store (even if the id is gone, EXT-043) → set `has_api_key` under a scoped lock → sync outside the lock.

### Flow 5 — Vault edit
Drawer save → `upsert_manual_service`. The backend sanitizes the card; it may delete the key **before** saving the Vault (EXT-043). It saves, commits, re-evaluates reminders and the alert, then returns the payload. **An unknown id returns Ok without saving** (EXT-026). The UI closes the drawer regardless of outcome (EXT-030).

### Flow 6 — Backup import
Preview (`preview_backup_json`) → confirm → `import_backup_json`: sanitize → snapshot (outside the lock) → `apply_backup` → `import_undo` stored → 10 s Undo toast. Undo refuses if the Vault changed, but the record is consumed regardless (EXT-034).

### Flow 7 — Alert
`finish_refresh` → `next_alert_level` per fresh bucket, unless silenced or muted → persist levels → a single highest-priority sound → a notification per alert. The plugin's delivery result is discarded (EXT-037).

### Flow 8 — Quit
`quit_app` or tray Quit → `cleanup_sound` → `shutdown_codex_client().await` → `exit(0)` → `RunEvent::Exit` (sound, JSONL cache flush, sync Codex shutdown via `try_lock`, EXT-017). Closing the window only hides it.

## A6. Sources of truth

| Data | Owner | Persisted at | Writers |
| :--- | :--- | :--- | :--- |
| Settings | `SharedInner.settings` | `settings.json` (+`.bak`) | `update_settings`, `snooze_alerts`, tray toggles, `set_live_api_key`, `apply_backup`, key migration, repair |
| Vault cards | `SharedInner.manual_services` | `manual_services.json` (+`.bak`) | Vault commands, auto-reset, linked sync, `apply_backup`, repair |
| API keys | OS key store | Keychain / DPAPI files / Secret Service | `set_live_api_key`, `set_manual_api_key`, key cleanup, migration |
| Live readings | `SharedInner.providers` | `last_snapshot.json` (throttled) | `refresh_provider` |
| History | `SharedInner.history` | `history.jsonl` | `finish_refresh`, clear/restore |
| Alert levels / reminders / check-ins | `SharedInner` | `alert_levels.json`, `notification_state.json`, `stale_checkins.json` | `finish_refresh`, Vault commands |
| Balance peaks | `SharedInner.balance_peaks` | `balance_peaks.json` | poll |
| Pending key deletes | file | `pending_key_deletes.json` | delete, import |
| Claude scan cache | `claude.rs` static | `~/.cache/ai-arsenal/…` | scan |
| UI preferences | browser `localStorage` | `arsenal:hud-density`, `arsenal:horizon-collapsed` | webview |
| DTO shapes | `models.rs` | — | mirrored by hand in `types.ts` (EXT-006) |

## A7. Invariants

| # | Invariant | Status | Evidence |
| :--- | :--- | :--- | :--- |
| I-1 | In-memory settings and Vault change only after a successful disk write | Enforced | Commands persist, then commit |
| I-2 | User and Vault read-modify-persist are serialized | Enforced | `write_lock` in commands, tray toggles, sync, key cleanup |
| I-3 | One full poll at a time; a provider's fetch and commit are serialized | Enforced | `poll_lock`, `provider_locks` |
| I-4 | History, reminder and snapshot commits reach disk in order | Enforced | `commit_lock` |
| I-5 | A stale history write never overwrites a newer clear | Enforced + tested | `stale_history_revision_write_is_skipped_after_newer_clear` |
| I-6 | Corrupt files are quarantined; `.bak` never receives bad bytes | **Violated** in the repair paths | EXT-035 |
| I-7 | Webview inputs are clamped or whitelisted | **Partial** | EXT-044 |
| I-8 | critical ≤ warn; all providers can never be hidden | Enforced | `clean_settings` |
| I-9 | Reset reminders fire once per milestone per cycle, ±30 min jitter | Enforced + tested | 6 tests |
| I-10 | Sent alert levels survive restart | Enforced + tested | `sent_alert_levels_survive_a_restart` |
| I-11 | Failed, unknown, expired and prepaid readings stay out of the tray minimum | Enforced + tested | 4 tests |
| I-12 | Tooltip ≤127 UTF-16 units | Enforced + tested | tooltip test |
| I-13 | Webview never regresses to an older payload | **Partial** | revision gate; bypassed on settings error (EXT-054) |
| I-14 | API keys never reach the webview or exports | Enforced | `build_payload`, export redaction |
| I-15 | A user-visible error is never replaced by a success message for the same action | **Violated** | EXT-001, EXT-030 |
| I-16 | A settings write changes only the fields its caller meant to change | **Violated** | EXT-002 |
| I-17 | Bucket ids are unique across providers | Desired, unenforced | EXT-012 |
| I-18 | TS types equal Rust DTOs | Desired, unenforced (fields currently match) | EXT-006 |
| I-19 | Alerts act only on fresh readings | **Partial** — fresh fetch, but possibly stale Claude data | EXT-027 |
| I-20 | A failed poll or sync never costs extra disk writes or network calls | **Violated** | EXT-031, EXT-036 |

No requirements document exists. These invariants were recovered from code and tests.

## A8. Runtime, resource and failure behaviour

- **Wakeups:**
  - The poller runs every 60 s by default. It doubles only when hidden and calm, and "calm" rarely holds: any bucket resetting within 2 h disqualifies it.
  - The Claude watcher re-checks every 60 s if `~/.claude` is missing.
  - When keys are set, each poll also makes HTTPS calls.
- **Disk:**
  - JSONL appends; a compaction and fsync per ~60 samples (INFERRED ~30 min).
  - The snapshot is rewritten every 300 s even when unchanged.
  - `manual_services.json`, plus `.bak` and 2 fsyncs, per linked card per poll (EXT-036).
- **Memory:** history is bounded (7 d × 3000 per bucket) but fully cloned on each delta (EXT-013 remainder). `last_cleared_history` holds one full copy until restart.
- **Blocking work on the main thread at startup:** key-store probes, `security` spawns or D-Bus calls, and diagnostics (EXT-041).
- **Failure visibility:**
  - There is no logging framework: 158 `let _ =`, one `eprintln!` in a test, 11 swallowed `.catch(() => {})` in `App.tsx`, and an error boundary with no logging (EXT-008).
  - Notification delivery failures are invisible (EXT-037).
- **Processes:**
  - Persistent `codex app-server`.
  - Per-poll `agy`.
  - `security` (macOS); zenity, kdialog and `gsettings` (Linux); `afplay` and the Linux audio players.
  - On Windows, `.cmd` shims may orphan grandchildren (EXT-040).

## A9. Drift summary (README and comments vs code)

| Claim | Status |
| :--- | :--- |
| Works offline / no network (from the earlier draft audit) | **CONTRADICTED** — HTTPS calls to DeepSeek and OpenRouter when keys are set (EXT-031) |
| Watcher "<200ms" (README) | **CONTRADICTED** — 250 ms debounce plus ≥1 s spacing |
| "Zero idle wakeups" (README, `monitor.rs:2277`) | **CONTRADICTED** — periodic poll and 60 s watcher re-check |
| Test counts 66 Rust / badge 82 (README) | Match a **Linux** run only; CI runs macOS/Windows (64/65) — INFERRED |
| Linux "checked" (README) | No Linux CI (EXT-039) |
| "importing keeps the current ones" / "Backups never contain keys" (`lib.rs:2015`) | **CONTRADICTED** by `apply_backup` keeping incoming keys (EXT-033) |
| "within 24 hours" / "24h" comments | Stale; Vault leads go to 72 h |
| "npm audit 0", "<50ms" | UNVERIFIED |

Full list: EXT-009, EXT-029.

## A10. Recommended future architecture (not implemented)

1. **Partial settings writes:** one `patch_settings` command that merges under `write_lock`, used by the UI and tray alike (EXT-002).
2. **Typed result contract** for every UI action (`Promise<boolean>` or a discriminated result), with success toasts only on success (EXT-001, EXT-030).
3. **Split `lib.rs` and `monitor.rs`** by domain: host/window, commands per domain, Vault, alerts, tray, polling (EXT-024).
4. **A single balance client** with backoff, shared by live cards and Vault sync (EXT-031, EXT-032).
5. **A provider metadata registry** sent in the payload (id, short name, icon key, capabilities such as `hideable`/`refreshable`) (EXT-005, EXT-038).
6. **DTO codegen** (ts-rs/specta) (EXT-006).
7. **Structured logging** to a rotating file (EXT-008).

## A11. Maintenance contract

- Update this file in the same change as any code that adds, removes or moves a subsystem, IPC command, persisted file, lock, or external contract.
- Keep the baseline header current. Before recording a baseline, run `git fetch` and confirm 0 ahead / 0 behind.
- `SYS-*` ids are stable: never renumber, never reuse. Record any new invariant in A7 along with its enforcement evidence.
