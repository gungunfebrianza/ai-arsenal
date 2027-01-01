# AI Arsenal — Feature Registry (Recovered)

> **Document type:** Evidence-based capability registry (Phase 0).
> **Companion documents:** [ARCHITECTURE.md](ARCHITECTURE.md) (authoritative for `SYS-*`, flows, data) · [EXTERNALITIES.md](EXTERNALITIES.md) (authoritative for `EXT-*` findings).
> **Authoritative for:** feature ids (`FEAT-*`), status dimensions, traceability, gaps, user journeys.

| Field | Value |
| :--- | :--- |
| Baseline commit | `9abca8887a8d0f97945851f7323a6a30ea9c41ff` (`9abca88`, branch `main`, clean tree) |
| Investigation date | 2027-01-02 |
| Scope / exclusions / evidence labels | Same as [ARCHITECTURE.md](ARCHITECTURE.md#evidence-classifications) |
| Tags / releases | None (0 git tags; no release workflow) |

## Executive Summary

- **32 features** identified (`FEAT-001` … `FEAT-032`): 26 user-facing, 3 developer/tooling, 2 infrastructure, 1 dormant compatibility path.
- **Implementation:** 30 IMPLEMENTED, 2 PARTIAL (FEAT-004 bridge depends on an undetected third-party loader; FEAT-007 Windows PATH discovery is narrower than macOS).
- **Integration:** 28 CONNECTED, 1 FEATURE FLAGGED (FEAT-027 demo mode, URL flag), 2 PARTIALLY CONNECTED (FEAT-028/029 scripts not wired to npm scripts or CI), 1 CONNECTED-but-dormant (FEAT-032 legacy migration; trigger condition probably never true — EXT-021).
- **Verification:** 13 features have existing unit tests that **were executed and passed during this audit** (29 Rust + 5 Vitest). 19 features are STATICALLY INSPECTED only. No integration, end-to-end, or live tests were executed; 3 live provider tests exist but are `#[ignore]`d.
- **Decision status:** **UNKNOWN for every feature.** The repository contains no decision records, ADRs, issues, or roadmap; commit messages prove implementation, not approval.
- **Operational & usage status:** **UNKNOWN for every feature.** Source exists on `origin/main`; no telemetry, release, or download evidence exists. Code references are not treated as usage evidence.

### Status vocabulary
Decision: PROPOSED / APPROVED / REJECTED / UNKNOWN · Implementation: PLANNED / STUB / PARTIAL / IMPLEMENTED / DEPRECATED / REMOVED / UNKNOWN · Integration: CONNECTED / PARTIALLY CONNECTED / DISCONNECTED / FEATURE FLAGGED / UNKNOWN · Verification: UNVERIFIED / STATICALLY INSPECTED / UNIT TESTED / INTEGRATION TESTED / END-TO-END TESTED / LIVE TESTED · Operational: UNRELEASED / RELEASED / ACTIVE / RETIRED / UNKNOWN · Usage: CONFIRMED USAGE / CONFIRMED NO USAGE WITHIN OBSERVATION SCOPE / UNKNOWN.

"UNIT TESTED" below means: unit tests exist **and** were executed at `9abca88` during this audit with a pass result. Tests cover the named functions only, not the whole feature.

---

## B3. Status Matrix

Decision = UNKNOWN, Operational = UNKNOWN, Usage = UNKNOWN for all rows (see summary); those columns are omitted to avoid repetition.

| ID | Feature | Owner | Implementation | Integration | Verification |
| :--- | :--- | :--- | :--- | :--- | :--- |
| FEAT-001 | Antigravity live quota | SYS-007 | IMPLEMENTED | CONNECTED | UNIT TESTED (parsers only) |
| FEAT-002 | Codex live quota (persistent RPC) | SYS-008 | IMPLEMENTED | CONNECTED | UNIT TESTED (mapping only) |
| FEAT-003 | Claude Code local activity telemetry | SYS-009 | IMPLEMENTED | CONNECTED | UNIT TESTED |
| FEAT-004 | Claude statusline bridge (exact 5h/7d %) | SYS-009 | PARTIAL | CONNECTED | UNIT TESTED (bucket math only) |
| FEAT-005 | Background polling, manual refresh, wake catch-up | SYS-003 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-006 | Claude telemetry file-watcher fast path | SYS-003 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-007 | CLI discovery, path overrides, diagnostics | SYS-006 | PARTIAL | CONNECTED | UNIT TESTED (2 helpers) |
| FEAT-008 | Dynamic tray icon, tooltip, menu summary, tray metric | SYS-005 | IMPLEMENTED | CONNECTED | UNIT TESTED (tooltip only) |
| FEAT-009 | Tray context-menu toggles & quit | SYS-001 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-010 | Low-quota threshold notifications (live) | SYS-004 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-011 | Unused-quota reset reminders (24h/12h/hourly) | SYS-004 | IMPLEMENTED | CONNECTED | UNIT TESTED |
| FEAT-012 | Notification sound engine + test sound/alert | SYS-011 | IMPLEMENTED | CONNECTED | UNIT TESTED (synthesis only) |
| FEAT-013 | Usage history, burn rate, sparkline forecast, clear history | SYS-010 / SYS-013 | IMPLEMENTED | CONNECTED | UNIT TESTED (backend) |
| FEAT-014 | Live Quota HUD (Bento/Detailed, Pulse, focus filter, expiring banner) | SYS-013 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-015 | Tactical Advisor | SYS-013 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-016 | Reset Horizon timeline | SYS-013 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-017 | Manual services CRUD, presets, reorder | SYS-014 / SYS-002 | IMPLEMENTED | CONNECTED | UNIT TESTED (sanitizers only) |
| FEAT-018 | Plasma Slidebar input control | SYS-014 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-019 | Manual service low-balance alerts | SYS-004 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-020 | Settings Studio | SYS-015 / SYS-002 | IMPLEMENTED | CONNECTED | UNIT TESTED (`clean_settings`, `merge_settings_patch`) + component tests of failure/patch paths (Phase 1) |
| FEAT-021 | Themes (Obsidian, Midnight, Glass, Light, System) | SYS-012 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-022 | Global toggle hotkey | SYS-001 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-023 | Start at login (`--minimized`) | SYS-001 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-024 | Flyout window behavior & keyboard shortcuts | SYS-001 / SYS-012 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-025 | Backup export (clipboard / Downloads) & import | SYS-002 / SYS-015 | IMPLEMENTED | CONNECTED | UNIT TESTED (`sanitize_backup_payload`) |
| FEAT-026 | Crash-safe storage & corruption recovery | SYS-010 | IMPLEMENTED | CONNECTED | UNIT TESTED |
| FEAT-027 | Browser demo mode (`?demo=1`) | SYS-016 | IMPLEMENTED | FEATURE FLAGGED | STATICALLY INSPECTED |
| FEAT-028 | Showcase media capture tool | SYS-017 | IMPLEMENTED | PARTIALLY CONNECTED | STATICALLY INSPECTED |
| FEAT-029 | App icon generation tool | SYS-017 | IMPLEMENTED | PARTIALLY CONNECTED | STATICALLY INSPECTED |
| FEAT-030 | CI build & test pipeline | SYS-017 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED (not run remotely by this audit) |
| FEAT-031 | Visibility-aware UI clock | SYS-012 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-032 | Legacy data-dir migration (`com.aiarsenal.app`) | SYS-010 | IMPLEMENTED | CONNECTED (dormant) | STATICALLY INSPECTED |

---

## B2. Feature Registry

Format per feature: **Purpose · Consumer · Entry · Implementation · Dependencies · Persistence · Configuration · Tests · Limitations · EXT · Evidence.** "Last verified commit" is `9abca88` for every entry (static inspection; tests executed where listed).

### FEAT-001 — Antigravity live quota monitoring
- **Purpose:** Show Gemini and partner-model 5h/weekly remaining fractions and reset times from the official Antigravity CLI.
- **Consumer:** end user (HUD, tray, alerts).
- **Entry:** background poll / `refresh_now` / tray "Refresh Now".
- **Implementation:** `providers/antigravity.rs::fetch_antigravity`, `resolve_agy_binary`, `parse_tsv_fallback`.
- **Dependencies:** `agy` binary logged in (external); SYS-006 discovery.
- **Persistence:** snapshot in memory; bucket samples → `history.json`.
- **Configuration:** `agyPathOverride`; `pollIntervalSecs`.
- **Tests:** `parses_tsv_fallback_cleanly`, `parses_agy_json_fixture` (struct parsing only — group/bucket mapping, sorting and "Partner Models" renaming in `fetch_antigravity` are not unit tested); `live_antigravity_cli_fetch_returns_snapshot` (ignored, not run).
- **Limitations:** 15 s timeout; bucket ids taken verbatim from CLI; TSV fallback window heuristic matches any name containing "5".
- **EXT:** EXT-007, EXT-012, EXT-022.
- **Evidence:** OBSERVED (code), VERIFIED (parsers pass).

### FEAT-002 — OpenAI Codex live quota (persistent app-server)
- **Purpose:** Show Codex 5h/weekly remaining, plan tier, credits, access state.
- **Entry:** same poll paths as FEAT-001.
- **Implementation:** `providers/codex.rs::fetch_codex`, `query_codex_rpc`, `connect_codex`, `PersistentCodexConn`, `snapshot_to_group`, `window_meta`.
- **Dependencies:** `codex` binary supporting `app-server --stdio` and `account/rateLimits/read` (external contract UNKNOWN beyond fixture).
- **Persistence:** history samples only.
- **Configuration:** `codexPathOverride`.
- **Tests:** `parses_codex_rate_limits_fixture` (passed); `live_codex_rpc_fetch_returns_snapshot` (ignored).
- **Limitations:** long-lived child process; 12 s timeout kills connection; `rateLimitsByLimitId` preferred over `rateLimits`; stderr tail in errors.
- **EXT:** EXT-017, EXT-018.
- **Evidence:** OBSERVED, VERIFIED (fixture test).

### FEAT-003 — Claude Code local activity telemetry
- **Purpose:** 5h/7d token & turn counts, last model, 7-day activity bars, without any network access.
- **Implementation:** `providers/claude.rs::scan_local_claude_activity`, `collect_recent_jsonl_files`, `parse_jsonl_from_offset`, `ingest_jsonl_line`, `build_seven_day_series`; UI `LiveProvidersTab.tsx::DailyActivityBars`.
- **Dependencies:** `~/.claude/projects/**/*.jsonl` format (external, UNKNOWN stability).
- **Persistence:** in-process `JSONL_CACHE` only.
- **Tests:** `deduplicates_streaming_assistant_chunks_by_message_id`, `parses_final_jsonl_line_without_trailing_newline_and_holds_truncated`, `builds_seven_day_activity_series` (all passed); live test ignored.
- **Limitations:** token totals include cache-read tokens (an accounting choice, INFERRED); "5h" is a rolling local window, not Anthropic's server window.
- **EXT:** EXT-022.
- **Evidence:** OBSERVED, VERIFIED (3 tests).

### FEAT-004 — Claude statusline bridge (exact Anthropic 5h/7d %)
- **Purpose:** Capture `rate_limits`, model, cost, context % from Claude Code's statusline stdin.
- **Entry:** Settings → CLIs & Data toggle; Live tab "Link" button; automatic upgrade at startup.
- **Implementation:** `claude.rs::install_bridge_plugin`, `remove_bridge_plugin`, `upgrade_bridge_plugin_if_outdated`, `BRIDGE_PLUGIN_SOURCE`, `build_claude_bucket`; `lib.rs::set_claude_bridge`.
- **Dependencies:** third-party **`statusline-toolkit`** loader that executes `~/.claude/statusline-plugins/*.py` (not detected by the app; only mentioned in README); Python 3 on the user's machine.
- **Persistence:** writes `~/.claude/statusline-plugins/ai_arsenal_bridge.py`; reads `~/.claude/ai-arsenal-claude-telemetry.json`.
- **Tests:** `active_claude_window_calculates_remaining`, `expired_claude_window_resets_safely` (passed). Install/upgrade/remove untested.
- **Limitations / why PARTIAL:** "installed" = file exists; no check that any loader runs it → badge may stay "BRIDGE READY" indefinitely. Telemetry age is not checked (EXT-027).
- **EXT:** EXT-001, EXT-016, EXT-027.
- **Evidence:** OBSERVED; external dependency INFERRED from README + comment.

### FEAT-005 — Background polling, manual refresh & wake catch-up
- **Implementation:** `monitor.rs::spawn_background_poller`, `poll_once`, `sync_on_flyout_open`; `lib.rs::refresh_now`, `MENU_REFRESH`; UI refresh buttons, `⌘R`/`Ctrl+R`.
- **Configuration:** `pollIntervalSecs` (UI 30 s…10 m; backend clamp 15…3600).
- **Limitations:** single-flight; slow provider delays all (EXT-018). Opening the flyout triggers a poll only if last poll is older than the interval.
- **EXT:** EXT-008, EXT-018. **Evidence:** OBSERVED.

### FEAT-006 — Claude telemetry file-watcher fast path
- **Implementation:** `monitor.rs::spawn_claude_telemetry_watcher` → `poll_single_provider("claude")`.
- **Limitations:** watches only the bridge telemetry file (not JSONL logs); ≥250 ms drain + ≥1 s spacing (README "<200ms" CONTRADICTED, EXT-009); exits silently on watcher error; polls for `~/.claude` existence every 60 s until present.
- **EXT:** EXT-008, EXT-009, EXT-016, EXT-018. **Evidence:** OBSERVED.

### FEAT-007 — CLI discovery, path overrides & diagnostics
- **Implementation:** `providers/mod.rs::resolve_cli_binary`, `augmented_path_env`, `extra_search_dirs`, `invalidate_cli_cache`, `collect_cli_diagnostics`; per-provider `detect_*_diagnostic`; UI "Live CLI Detection" + Re-scan (= `refresh_now`).
- **Tests:** `expands_tilde_prefix_to_home_dir`, `resolve_cli_binary_prefers_non_empty_override` (passed).
- **Why PARTIAL:** Windows does not augment `PATH` (`configure_cli_command` Windows branch only sets `CREATE_NO_WINDOW`) and has 2 candidates per CLI vs 4–7 on macOS — adequate only if tools are on the inherited PATH (INFERRED).
- **EXT:** EXT-001, EXT-005, EXT-020, EXT-025. **Evidence:** OBSERVED.

### FEAT-008 — Dynamic tray icon, tooltip, menu summary & tray metric
- **Implementation:** `monitor.rs::update_tray_appearance`, `find_tray_metric`, `summarize_*`, `truncate_utf16`; `tray_icon.rs::render_quota_tray_icon`; Settings select "Menu Bar Icon Metric".
- **Configuration:** `trayMetric` (`lowest_all`, `lowest_<provider>`, or a bucket id).
- **Tests:** `tray_tooltip_respects_windows_127_utf16_limit` (passed). Icon renderer untested.
- **Limitations:** icon colors fixed at 50 %/20 % regardless of user thresholds; bucket-id options hardcoded to external ids; unknown id silently falls back to lowest.
- **EXT:** EXT-003, EXT-005, EXT-007. **Evidence:** OBSERVED.

### FEAT-009 — Tray context-menu toggles & quit
- **Implementation:** `lib.rs::run` `on_menu_event` handlers `MENU_NOTIFICATIONS`, `MENU_SOUND`, `MENU_RESET_REMINDERS`, `MENU_AUTOSTART`, `MENU_OPEN`, `MENU_QUIT`.
- **Limitations:** three near-duplicate handlers; persistence failure silently aborts toggle; can be overwritten by a concurrent stale settings save from the UI (EXT-002).
- **EXT:** EXT-002, EXT-024. **Evidence:** OBSERVED.

### FEAT-010 — Low-quota threshold notifications (live providers)
- **Implementation:** alert loop in `monitor.rs::apply_snapshots`; `dispatch_notification`; `cue_priority`.
- **Configuration:** `notificationsEnabled`, `warnThresholdPct`, `criticalThresholdPct`.
- **Tests:** none for the threshold loop.
- **Limitations:** dedup state not persisted → re-alerts after every app restart; automatic notification failures ignored.
- **EXT:** EXT-008, EXT-012, EXT-015, EXT-022. **Evidence:** OBSERVED.

### FEAT-011 — Unused-quota reset reminders (24h / 12h / hourly)
- **Implementation:** `monitor.rs::is_long_reset_window`, `compute_reset_milestone_hour`, `collect_expiring_quotas`, `evaluate_reset_reminders`, `build_reset_reminder_notification`; persisted in `notification_state.json`; UI badges/banner; tray "Reset Watch" line + amber icon dot.
- **Configuration:** `resetRemindersEnabled`, `resetReminderMinRemainingPct` (1/5/10/25).
- **Tests:** 6 tests in `monitor.rs::tests` (passed).
- **Limitations:** UI uses a different long-window rule and a fixed 10 % urgency cut-off (EXT-003/004).
- **EXT:** EXT-003, EXT-004, EXT-008, EXT-012. **Evidence:** VERIFIED (tests) + OBSERVED.

### FEAT-012 — Notification sound engine & test actions
- **Implementation:** `sound.rs` (all); `lib.rs::play_test_sound`, `send_test_notification`; Settings "Notifications & Sound Studio" (visualizer is a CSS animation on an 820 ms timer, not audio-driven).
- **Configuration:** `notificationSoundEnabled`, `notificationSoundStyle` (chime/ping/radar/system), `notificationSoundVolume` (10–100).
- **Tests:** `builds_valid_riff_wave_buffer`, `volume_scales_peak_amplitude_monotonically`, `all_styles_and_cues_produce_non_empty_wav` (passed). Playback untested.
- **Limitations:** Linux no-op; Windows "system" style ignores volume (UI hides the slider).
- **EXT:** EXT-001, EXT-010, EXT-025. **Evidence:** VERIFIED (synthesis) + OBSERVED.

### FEAT-013 — Usage history, burn rate, sparkline forecast & clear history
- **Implementation:** `storage.rs::record_snapshot_history`, `enforce_per_bucket_cap`, `compute_burn_rates`, `downsample_points`, `clear_history`; `lib.rs::clear_usage_history`; UI `Sparkline.tsx`, `BucketCard` ("DEPLETES EARLY").
- **Tests:** `burn_rate_ignores_upward_resets`, `history_deduplicates_unchanged_samples_within_heartbeat`, `per_bucket_cap_never_evicts_other_buckets`, `stale_history_revision_write_is_skipped_after_newer_clear` (passed).
- **Limitations:** effective retention < 7 d for steady buckets; depletion logic duplicated in UI; clear-vs-poll race.
- **EXT:** EXT-001, EXT-012, EXT-013, EXT-014, EXT-023, EXT-024, EXT-029. **Evidence:** VERIFIED + OBSERVED.

### FEAT-014 — Live Quota HUD
- **Implementation:** `LiveProvidersTab.tsx::{LiveProvidersTab, BucketCard, MiniRadialGauge, ExpiringResetBanner}`; density toggle in `App.tsx` (`localStorage` `arsenal:hud-density`); provider focus via Pulse click, advisor/horizon click, keys `0`–`3`.
- **Limitations:** provider names/icons hardcoded; banner shown only for ≥2 expiring items (single item surfaced by advisor).
- **EXT:** EXT-003, EXT-005, EXT-023. **Evidence:** OBSERVED.

### FEAT-015 — Tactical Advisor
- **Implementation:** `TacticalAdvisor.tsx` — priority 1 `BURN FIRST` (expiring ≥10 %), priority 2 `SWITCH TO` (hot burn <2.2 h ETA or <22 %, alternative ≥45 %), priority 3 `OPTIMAL`, fallback `OFFLINE`.
- **Limitations:** thresholds hardcoded and not user-configurable; purely advisory (no action taken).
- **EXT:** EXT-003, EXT-005. **Evidence:** OBSERVED.

### FEAT-016 — Reset Horizon timeline
- **Implementation:** `ResetHorizon.tsx` (log scale Now→5h→24h→7d, hover readout, urgent pulse); shown only when focus filter = all.
- **EXT:** EXT-003, EXT-004, EXT-005. **Evidence:** OBSERVED.

### FEAT-017 — Manual services ("My Arsenal") CRUD, presets, reorder
- **Implementation:** `ManualServicesTab.tsx` (6 presets, drawer form, compact view, grip drag-and-drop armed on hover/pointerdown, ↑/↓ reorder, refill/reset, delete); `lib.rs::{upsert_manual_service, update_manual_service_value, reorder_manual_services, delete_manual_service}`.
- **Persistence:** `manual_services.json` (+ `.bak`).
- **Tests:** backend sanitizers (`sanitize_bounds_guards_non_finite_floats`, backup sanitizer) passed; UI: only the save-failure path is tested (2 tests in `src/App.settings.test.tsx`, Phase 1).
- **Limitations:** delete is immediate with no confirm/undo; upsert with an unknown id silently does nothing; `compactView` not persisted. The editor drawer closing after a failed save (EXT-030) was fixed in Phase 1.
- **EXT:** EXT-026, EXT-030. **Evidence:** OBSERVED.

### FEAT-018 — Plasma Slidebar input control
- **Implementation:** `ArsenalSlidebar.tsx` (24 cells, 25 % magnetic snaps unless Shift, wheel only when focused/Shift/Alt, 180 ms debounced commit, keyboard, inline numeric edit, ±2 %/±10 % chips, floating delta pill); reused by Settings for volume/thresholds.
- **Limitations:** low-health colors fixed (20 %/35 %), independent of each service's `alertBelowPct`; ratio ignores `min` (settings sliders with min 5/10 render from 0).
- **EXT:** EXT-003. **Evidence:** OBSERVED.

### FEAT-019 — Manual service low-balance alerts
- **Implementation:** `monitor.rs::check_manual_service_alert` (called only from manual value/upsert commands); key `manual:<id>`; hysteresis +5 pp.
- **Configuration:** per-service `alertBelowPct` (1–95, blank = off); master `notificationsEnabled`.
- **Limitations:** evaluated only when the user edits a value (manual services are not time-based) — consistent with a manual tracker (INFERRED intentional).
- **EXT:** EXT-015. **Evidence:** OBSERVED.

### FEAT-020 — Settings Studio
- **Implementation:** `SettingsTab.tsx` sections General / Alerts & Sound / CLIs & Data; `api.patchSettings` → `lib.rs::patch_settings` → `commit_settings` (`merge_settings_patch`, `clean_settings`). `update_settings` (full replace) is still registered but unused by the UI since Phase 1.
- **Tests:** `clean_settings_sanitizes_sound_and_reset_reminder_options` plus 5 `merge_settings_patch` tests (Rust, passed); `src/App.settings.test.tsx` (Vitest + jsdom, 15 tests, passed) covers failed actions and interleaved/stale writes.
- **Limitations:** EXT-001 and EXT-002 remediated in Phase 1 (commit `5bfe33f` on branch `phase-1-feedback-settings-integrity`); manual hotkey-conflict check on macOS/Windows still pending.
- **EXT:** EXT-001, EXT-002, EXT-006, EXT-024. **Evidence:** OBSERVED.

### FEAT-021 — Themes
- **Implementation:** `App.tsx` theme effect (`data-theme`, `system` follows `prefers-color-scheme`, light→`light`, dark→`obsidian`); `styles.css` `:root[data-theme="obsidian|midnight|glass|light"]`; macOS window transparency via `tauri.macos.conf.json`.
- **EXT:** EXT-009, EXT-029. **Evidence:** OBSERVED.

### FEAT-022 — Global toggle hotkey
- **Implementation:** `lib.rs::register_global_shortcut`, `swap_global_shortcut`; options Ctrl+Shift+A (default) / Alt+Shift+A / Ctrl+Alt+A / Off.
- **Limitations:** boot-time registration failure is silent; UI failure message is masked (EXT-001).
- **EXT:** EXT-001, EXT-008. **Evidence:** OBSERVED.

### FEAT-023 — Start at login (`--minimized`)
- **Implementation:** `tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, ["--minimized"])`; `lib.rs::set_autostart`, `MENU_AUTOSTART`; re-sync in `sync_on_flyout_open`.
- **EXT:** EXT-001, EXT-010. **Evidence:** OBSERVED.

### FEAT-024 — Flyout window behavior & keyboard shortcuts
- **Implementation:** `lib.rs::{position_flyout_window, show_flyout, hide_flyout, toggle_flyout}`, blur-hide with 260 ms bounce guard, pin (`pinWindow`), single-instance reopen, macOS Accessory + Edit menu + all Spaces, Win11 `DWMWCP_ROUND`; `App.tsx` keys (`Esc`, `⌘/Ctrl+1/2/3/,`, `⌘/Ctrl+R`, `⌘/Ctrl+P`, `0–3`); `data-tauri-drag-region` header.
- **EXT:** EXT-002, EXT-010, EXT-024. **Evidence:** OBSERVED.

### FEAT-025 — Backup export & import
- **Implementation:** `lib.rs::{export_backup_json, export_backup_to_downloads, import_backup_json, sanitize_backup_payload}`; Settings "Save Backup" (→ `~/Downloads/ai-arsenal-backup-<timestamp>.json`, fallback app data), "Copy JSON" (clipboard), "Import".
- **Scope:** settings + manual services only (history and reminder state excluded).
- **Tests:** `sanitize_backup_rejects_unsupported_version`, `sanitize_backup_clamps_and_deduplicates_services` (passed).
- **EXT:** EXT-008, EXT-024. **Evidence:** VERIFIED (sanitizer) + OBSERVED.

### FEAT-026 — Crash-safe storage & corruption recovery
- **Implementation:** `storage.rs::{write_json_atomic, load_json_with_recovery, cleanup_stale_tmp_files}`.
- **Tests:** `corrupt_primary_recovers_from_backup_and_quarantines_corrupt_copy` (passed).
- **EXT:** EXT-013. **Evidence:** VERIFIED + OBSERVED.

### FEAT-027 — Browser demo mode
- **Implementation:** `demoData.ts::{isBrowserDemoMode, createDemoPayload}` + branches in `api.ts`; params `?demo=1`, `?theme=`, `?tab=`.
- **Consumer:** developers / `scripts/capture-showcase.mjs` (INFERRED).
- **Limitations:** in-memory only; import/clear-history are no-ops; `exportBackupToDownloads` returns a fake Windows path; without `?demo=1` a plain browser shows IPC errors.
- **EXT:** EXT-006, EXT-009, EXT-019. **Evidence:** OBSERVED.

### FEAT-028 — Showcase media capture tool
- **Implementation:** `scripts/capture-showcase.mjs` (runs `npm run build`, serves `dist/`, drives Chrome via CDP, encodes with ffmpeg into `docs/assets/`).
- **Why PARTIALLY CONNECTED:** not exposed as an npm script; not run in CI; requires Chrome + ffmpeg.
- **EXT:** EXT-019, EXT-020. **Evidence:** OBSERVED.

### FEAT-029 — App icon generation tool
- **Implementation:** `scripts/generate-icons.mjs` → `src-tauri/icons/{32x32,128x128,128x128@2x,icon}.png`, `icon.ico`, `icon.icns`.
- **Why PARTIALLY CONNECTED:** manual invocation only. **Evidence:** OBSERVED.

### FEAT-030 — CI build & test pipeline
- **Implementation:** `.github/workflows/ci.yml` (macOS + Windows matrix).
- **Limitations:** no Linux job; live tests never run; artifacts not uploaded; remote CI status not checked in this audit (UNKNOWN).
- **EXT:** EXT-022, EXT-025, EXT-028. **Evidence:** OBSERVED.

### FEAT-031 — Visibility-aware UI clock
- **Implementation:** `ClockText.tsx` shared store; paused on `document.hidden` or native `arsenal://visibility=false`; starts paused under Tauri until `is_window_visible` resolves; `useMinuteClockMs` quantizes to 60 s.
- **EXT:** EXT-020. **Evidence:** OBSERVED.

### FEAT-032 — Legacy data-directory migration
- **Implementation:** `storage.rs::migrate_legacy_dir_if_needed` (copy 4 files from sibling `com.aiarsenal.app` if destination files are absent).
- **Status note:** identifier is already `com.aiarsenal.monitor` in the initial commit `f33ac1f`; the legacy id never appears in git history as a live identifier → trigger condition likely only true for pre-repository installs (INFERRED). Intentionally dormant compatibility code.
- **EXT:** EXT-021. **Evidence:** OBSERVED + INFERRED.

---

## B4. Feature Traceability

| Feature | Entry point | Subsystem | Data | Tests (executed, passed) | Missing links |
| :--- | :--- | :--- | :--- | :--- | :--- |
| FEAT-001 | poll loop | SYS-007 | history.json | 2 parser tests | mapping logic untested; live test not run |
| FEAT-002 | poll loop | SYS-008 | history.json | 1 fixture test | RPC lifecycle untested |
| FEAT-003 | poll loop | SYS-009 | JSONL cache (mem) | 3 | scan over real tree untested |
| FEAT-004 | `set_claude_bridge`, startup | SYS-009 | `~/.claude/*` | 2 | install/upgrade/remove; loader presence |
| FEAT-005 | `spawn_background_poller`, `refresh_now` | SYS-003 | — | 0 | all |
| FEAT-006 | notify watcher | SYS-003 | telemetry file | 0 | all |
| FEAT-007 | diagnostics, Settings | SYS-006 | settings.json | 2 | discovery search order |
| FEAT-008 | `update_tray_appearance` | SYS-005 | — | 1 | icon render, metric selection |
| FEAT-009 | tray menu | SYS-001 | settings.json | 0 | all |
| FEAT-010 | `apply_snapshots` | SYS-004 | mem | 0 | all |
| FEAT-011 | `apply_snapshots` | SYS-004 | notification_state.json | 6 | persistence round-trip |
| FEAT-012 | alerts, test commands | SYS-011 | tmp wav | 3 | playback |
| FEAT-013 | `apply_snapshots`, `clear_usage_history` | SYS-010/013 | history.json | 4 | UI forecast |
| FEAT-014–016 | Live tab | SYS-013 | — | 0 | all (no component tests) |
| FEAT-017 | Manual tab | SYS-014/002 | manual_services.json | 2 (sanitizers) | command handlers, UI |
| FEAT-018 | component | SYS-014 | — | 0 | all |
| FEAT-019 | manual commands | SYS-004 | mem | 0 | all |
| FEAT-020 | Settings tab | SYS-015/002 | settings.json | 6 Rust + 13 UI (Phase 1) | command handler through `AppState`, hotkey conflict on real OS |
| FEAT-021 | `App` effect | SYS-012 | settings.json | 0 | — |
| FEAT-022–024 | OS host | SYS-001 | settings.json | 0 | all |
| FEAT-025 | Settings tab | SYS-002 | Downloads file | 2 | export, import rollback |
| FEAT-026 | storage | SYS-010 | all JSON | 1 | Windows rename retry |
| FEAT-027 | `api.ts` | SYS-016 | mem | 0 | — |
| FEAT-028–030 | scripts/CI | SYS-017 | docs/assets, icons | n/a | — |
| FEAT-031 | `ClockText` | SYS-012 | — | 0 | all |
| FEAT-032 | `AppStorage::new` | SYS-010 | legacy dir | 0 | all |

Frontend test coverage: `src/utils/format.test.ts` (5 tests) covers `formatCountdown`, `formatCountdownCompact`, `formatRelativeTime`, `formatHoursShort`, `getHealthColor`, `formatUnitValue`, `formatUnitDelta` — supporting FEAT-013/014/017/018 presentation only.

---

## B5. Feature Gaps

| Gap type | Finding | EXT |
| :--- | :--- | :--- |
| Implemented without entry point | At baseline none (all 18 IPC commands called from `api.ts`). Since Phase 1, `update_settings` has no UI caller (superseded by `patch_settings`, kept for compatibility) — OBSERVED | EXT-002 |
| Exported but unused | `ClockText.tsx::useWallClockMs` | EXT-020 |
| UI elements without functional behavior | None found. The "acoustic visualizer" is a timed CSS animation (cosmetic by design) | — |
| Backend without consumer | None found in command layer | — |
| Dependencies without consumers | JS packages `@tauri-apps/plugin-autostart`, `@tauri-apps/plugin-notification` | EXT-010 |
| Missing persistence | Threshold-alert dedup (`alert_levels_sent`), provider snapshots, manual `compactView` | EXT-015 |
| Incomplete authorization | N/A (single local user). Capability grants exceed frontend usage | EXT-010 |
| Failure feedback | Settings/actions can show success after failure | EXT-001 |
| Features without meaningful tests | FEAT-005, 006, 009, 010, 014–016, 018, 019, 021–024, 031, 032 | EXT-022 |
| Described in docs, absent/contradicted in code | README "<200ms" watcher latency, "Zero Idle Wakeups", "automatically gets … Tactical Advisor … menu bar summaries" for new providers | EXT-009 |
| In code, absent from docs | Browser demo mode (`?demo=1`), legacy migration, corrupt-file quarantine naming, `trayMetric` bucket options, data file locations | EXT-009 |
| Demonstration-only | FEAT-027 demo mode (isolated by runtime check) | EXT-019 |
| Dependent on unavailable/undetected infrastructure | FEAT-004 needs third-party `statusline-toolkit`; FEAT-001/002 need logged-in CLIs | EXT-016 |

---

## B6. Critical User Journeys

### J-1 Glance at remaining quota
- **Start:** app running (login item or manual launch); at least one CLI installed.
- **Capabilities:** FEAT-001/002/003, FEAT-005, FEAT-008, FEAT-014.
- **Expected:** tray ring shows lowest remaining %; flyout shows per-provider buckets with countdowns.
- **Observed implementation:** ARCHITECTURE Flow 2. First poll at startup; tray shows "--" until then.
- **Failure conditions:** CLI missing/not logged in → provider error card + Retry; all providers down → tray "!!" red ring.
- **Verification:** provider parsers unit tested; end-to-end UNVERIFIED.
- **Uncertainty:** external schema drift; real polling cost.

### J-2 Get warned before running out
- **Capabilities:** FEAT-010, FEAT-012, FEAT-013, FEAT-015.
- **Expected:** notification + sound at warn/critical thresholds; "DEPLETES EARLY"/"SWITCH TO" hints.
- **Failure conditions:** macOS notification permission denied (error surfaced only on test notification); re-alert after restart (EXT-015).
- **Verification:** STATICALLY INSPECTED only.

### J-3 Don't waste unused weekly quota
- **Capabilities:** FEAT-011, FEAT-016, FEAT-015, FEAT-008.
- **Expected:** reminders at ~24 h, 12 h, then hourly; tray amber dot; "BURN FIRST".
- **Verification:** reminder scheduling UNIT TESTED (6 tests); UI/tray rendering STATICALLY INSPECTED.
- **Uncertainty:** UI urgency rule differs from notification rule (EXT-003/004).

### J-4 Get exact Claude subscription quota
- **Start:** Claude Code installed; user enables bridge.
- **Capabilities:** FEAT-004, FEAT-006, FEAT-003.
- **Expected:** after next prompt, "LIVE QUOTA" badge with 5h/weekly bars.
- **Failure conditions:** `statusline-toolkit` not installed → badge stays "BRIDGE READY" with no diagnostic (EXT-016); stale telemetry shown as live (EXT-027).
- **Verification:** bucket math UNIT TESTED; journey UNVERIFIED.

### J-5 Track a custom credit pool
- **Capabilities:** FEAT-017, FEAT-018, FEAT-019.
- **Expected:** add preset, scrub level, persisted, low-balance alert.
- **Failure conditions:** disk write failure → error toast, state unchanged (I-1); accidental delete unrecoverable except from `.bak`/backup (EXT-026).
- **Verification:** sanitizers UNIT TESTED; UI UNVERIFIED.

### J-6 Move to a new machine / recover
- **Capabilities:** FEAT-025, FEAT-026.
- **Expected:** export JSON, import elsewhere.
- **Failure conditions:** invalid/unsupported version → error; hotkey conflict → kept previous hotkey silently (toast "Backup restored" still shown).
- **Verification:** sanitizer UNIT TESTED; import rollback UNVERIFIED.

### J-7 Configure the app
- **Capabilities:** FEAT-020–024, FEAT-007.
- **Failure conditions:** hotkey taken / autostart failure / bridge write failure → success toast masks error (EXT-001); concurrent tray toggle reverted (EXT-002).
- **Verification:** `clean_settings` UNIT TESTED only.

---

## B7. Feature Maintenance Contract

When a coding agent **adds** a feature:
1. Allocate the next unused `FEAT-NNN` (never reuse; current max `FEAT-032`).
2. Add a status-matrix row and a registry block with paths/symbols, owning `SYS-*` (or "ownership unresolved"), tests, and related `EXT-*`.
3. Set Decision status to APPROVED only with a linked decision record (issue/PR/ADR); otherwise UNKNOWN or PROPOSED.
4. Mark Verification from tests **actually executed** in that change; record the commit.

When **modifying** a feature: update paths/symbols, limitations, tests, traceability row, and "Last verified commit".

When **deprecating/removing:** keep the entry, set Implementation to DEPRECATED or REMOVED with commit and reason, and update linked `EXT-*` status (e.g. REMEDIATED).

Never infer Operational or Usage status from code references; require telemetry, release, or user evidence.
