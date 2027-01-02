# AI Arsenal — Recovered Feature Inventory

> **Document type:** Recovered capability inventory (Phase 0 re-baseline). It lists what the code implements at the baseline. It is not a roadmap.
> **Companion documents:** [ARCHITECTURE.md](ARCHITECTURE.md) (`SYS-*`) · [EXTERNALITIES.md](EXTERNALITIES.md) (`EXT-*`).
> **Authoritative for:** `FEAT-*` ids, implementation, integration and verification status, journeys.

| Field | Value |
| :--- | :--- |
| Baseline | `429030f`, `main`, up to date with `origin/main` (see [ARCHITECTURE header](ARCHITECTURE.md)) |
| Investigation date | 2027-01-02 |

## B1. Status vocabulary

Each feature has six independent statuses:

| Dimension | Values |
| :--- | :--- |
| Decision | PROPOSED / APPROVED / REJECTED / UNKNOWN |
| Implementation | PLANNED / STUB / PARTIAL / IMPLEMENTED / DEPRECATED / REMOVED / UNKNOWN |
| Integration | CONNECTED / PARTIALLY CONNECTED / DISCONNECTED / FEATURE FLAGGED / UNKNOWN |
| Verification | UNVERIFIED / STATICALLY INSPECTED / UNIT TESTED / INTEGRATION TESTED / END-TO-END TESTED / LIVE TESTED |
| Operational | UNRELEASED / RELEASED / ACTIVE / RETIRED / UNKNOWN |
| Usage | CONFIRMED USAGE / CONFIRMED NO USAGE WITHIN OBSERVATION SCOPE / UNKNOWN |

- **Decision, Operational and Usage are UNKNOWN for every feature.** There are no decision records, no tags or releases, and no telemetry.
- **"UNIT TESTED"** means unit tests exist **and** passed at `429030f` on macOS during this audit. They cover only the named functions, not the whole feature.
- **"UNIT TESTED (Linux only)"** means the tests exist but were not compiled on macOS or in CI.

## B2. Status matrix

| ID | Feature | SYS | Impl | Integration | Verification |
| :--- | :--- | :--- | :--- | :--- | :--- |
| FEAT-001 | Antigravity live quota | SYS-007 | IMPLEMENTED | CONNECTED | UNIT TESTED (parsers) |
| FEAT-002 | Codex live quota, plan, credits | SYS-008 | IMPLEMENTED | CONNECTED | UNIT TESTED (fixture mapping) |
| FEAT-003 | Claude exact 5h/7d limits via statusline bridge | SYS-009 | PARTIAL | CONNECTED | UNIT TESTED (bridge script, window maths) |
| FEAT-004 | Claude local token, model and 7-day activity telemetry | SYS-009 | IMPLEMENTED | CONNECTED | UNIT TESTED |
| FEAT-005 | Claude reading freshness badge | SYS-009 | IMPLEMENTED | CONNECTED | UNIT TESTED |
| FEAT-006 | DeepSeek / OpenRouter live balance cards | SYS-010 | IMPLEMENTED | CONNECTED | UNIT TESTED (DeepSeek peak only) |
| FEAT-007 | CLI discovery, path override, validate/browse, diagnostics | SYS-006 / SYS-019 | PARTIAL | CONNECTED | UNIT TESTED (2 helpers) |
| FEAT-008 | Background polling, smart polling, failure backoff, per-provider refresh | SYS-003 | IMPLEMENTED | CONNECTED | UNIT TESTED (backoff) |
| FEAT-009 | Keep last good reading; stale-data banner | SYS-003 / SYS-017 | IMPLEMENTED | CONNECTED | UNIT TESTED (merge) |
| FEAT-010 | Low / Critical threshold alerts | SYS-004 | IMPLEMENTED | CONNECTED | UNIT TESTED |
| FEAT-011 | Quota-back alerts | SYS-004 | IMPLEMENTED | CONNECTED | UNIT TESTED |
| FEAT-012 | Unused-quota reset reminders (live long windows) | SYS-004 | IMPLEMENTED | CONNECTED | UNIT TESTED |
| FEAT-013 | Snooze, quiet hours, mute provider / reset cycle | SYS-004 / SYS-019 | IMPLEMENTED | CONNECTED | UNIT TESTED (snooze, mute; quiet hours untested) |
| FEAT-014 | Tray ring icon, menu-bar title, tooltip, tray metric | SYS-005 | IMPLEMENTED | CONNECTED | UNIT TESTED (tooltip, tray minimum) |
| FEAT-015 | Tray menu toggles (notifications, sound, reminders, snooze, autostart) | SYS-005 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-016 | Flyout window: tray positioning, blur-hide, pin, height presets | SYS-001 | IMPLEMENTED | CONNECTED | UNIT TESTED (size helper only) |
| FEAT-017 | Mini HUD | SYS-001 / SYS-016 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-018 | Global toggle hotkey (pills + recorder) | SYS-001 / SYS-019 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-019 | Start at login | SYS-001 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-020 | Themes (5), vibrancy / Acrylic, live theme preview | SYS-001 / SYS-016 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-021 | Command palette | SYS-016 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-022 | Quick log (`flow -100`, `+20`, `=12.5`) | SYS-016 | IMPLEMENTED | CONNECTED | UNIT TESTED (parser) |
| FEAT-023 | Keyboard navigation | SYS-016 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-024 | Toasts with Undo; data-notice banner | SYS-016 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-025 | Error boundary recovery screen | SYS-016 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-026 | Usage history, burn rate, sparkline, bucket history chart, clear/restore | SYS-013 / SYS-017 | IMPLEMENTED | CONNECTED | UNIT TESTED (backend) |
| FEAT-027 | Tactical Advisor | SYS-017 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-028 | Reset Horizon | SYS-017 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |
| FEAT-029 | Vault cards: CRUD, presets, reorder, delete with undo | SYS-011 / SYS-018 | IMPLEMENTED | CONNECTED | UNIT TESTED (sanitizers, key grace) |
| FEAT-030 | Vault reset cadence, renew, auto-reset, monthly spend | SYS-011 | IMPLEMENTED | CONNECTED | UNIT TESTED |
| FEAT-031 | Vault reminders, check-ins, low-balance alert | SYS-004 / SYS-011 | PARTIAL | CONNECTED | UNIT TESTED (reminders) |
| FEAT-032 | Vault per-card API balance sync | SYS-011 / SYS-012 | IMPLEMENTED | CONNECTED | UNIT TESTED (DeepSeek parse, spend) |
| FEAT-033 | Secure API key storage (Keychain / DPAPI / Secret Service) | SYS-012 | IMPLEMENTED | CONNECTED | UNIT TESTED (Windows & Linux only; none on macOS) |
| FEAT-034 | Backup export / copy / download; import with preview and undo | SYS-014 | IMPLEMENTED | CONNECTED | UNIT TESTED (preview, sanitizer) |
| FEAT-035 | Notification sound engine; test sound / test alert | SYS-015 | IMPLEMENTED | CONNECTED | UNIT TESTED (synthesis) |
| FEAT-036 | Settings Studio (all sections) | SYS-019 | IMPLEMENTED | CONNECTED | UNIT TESTED (`clean_settings` only) |
| FEAT-037 | Crash-safe storage, repair and recovery notices | SYS-013 | IMPLEMENTED | CONNECTED | UNIT TESTED |
| FEAT-038 | Copy fleet status | SYS-016 | IMPLEMENTED | CONNECTED | UNIT TESTED |
| FEAT-039 | Browser demo mode (`?demo=1`) | SYS-020 | IMPLEMENTED | FEATURE FLAGGED | STATICALLY INSPECTED |
| FEAT-040 | Linux install / uninstall script | SYS-020 | IMPLEMENTED | DISCONNECTED (manual script) | UNVERIFIED |
| FEAT-041 | Showcase capture & icon generation scripts | SYS-020 | IMPLEMENTED | DISCONNECTED (not in npm/CI) | UNVERIFIED |
| FEAT-042 | Legacy data-dir migration (`com.aiarsenal.app`) | SYS-013 | IMPLEMENTED | CONNECTED (likely never triggers) | STATICALLY INSPECTED |
| FEAT-043 | Legacy plaintext API key migration to OS store | SYS-003 / SYS-012 | IMPLEMENTED | CONNECTED | STATICALLY INSPECTED |

**Summary:**
- **Implementation:** 40 IMPLEMENTED, 3 PARTIAL (FEAT-003, FEAT-007, FEAT-031).
- **Integration:** 40 CONNECTED (one of them, FEAT-042, likely never triggers), 1 FEATURE FLAGGED (FEAT-039), 2 DISCONNECTED (FEAT-040, FEAT-041). No PARTIALLY CONNECTED.
- **Verification:** 27 UNIT TESTED (named functions only), 14 STATICALLY INSPECTED, 2 UNVERIFIED.
- **No feature has component, integration or end-to-end tests at the baseline.** The webview had no DOM test environment (EXT-022).
- **Phase 1 delta (commit `4a0d73a`, merged to `main` in `9486ec1`):** adds `jsdom` and `src/App.feedback.test.tsx` (17 App-level tests with a mocked backend). These cover the failure feedback of FEAT-013, 016, 018, 019, 020, 021, 029, 032, 035, 036 and the partial settings writes, plus 5 Rust `merge_settings_patch` tests. The matrix above still describes `429030f`.
- **Phase 2 delta (commit `1b42733` on branch `phase-2-secret-backup-integrity`, not yet merged to `main`):** 6 Rust tests: backup import drops keys (FEAT-034), the import-undo check and the undo-aware key purge (FEAT-034, 033), settings and Vault repair keep `.bak` (FEAT-037), and the Windows key-file replace (FEAT-033). Card key ordering (FEAT-032, 033) changed but is STATICALLY INSPECTED only.

## B3. Feature registry

### FEAT-001 — Antigravity live quota
- **Implementation:** `antigravity.rs::fetch_antigravity` runs `agy usage --json` (15 s timeout). Parses the JSON, with a TSV fallback. Buckets are sorted 5h, weekly, other; the Claude-via-Antigravity group is renamed.
- **Tests:** `parses_agy_json_fixture`, `parses_tsv_fallback_cleanly`, `missing_reading_is_unknown_not_zero_percent`; one live test (ignored).
- **Limitations:** TSV heuristic `contains("5")`; bucket ids used verbatim as global keys; unbounded error text.
- **EXT:** EXT-012.

### FEAT-002 — Codex live quota, plan, credits
- **Implementation:** a persistent `codex app-server --stdio` child; `account/rateLimits/read`; Plan/Credits/Access metrics.
- **Tests:** `parses_codex_rate_limits_fixture`; one live test (ignored).
- **Limitations:** a 240–360 min window is labelled "5h"; `usedPercent` must be an integer; the child stays alive while Codex is hidden; `.cmd` shim orphans on Windows (SUSPECTED).
- **EXT:** EXT-017, EXT-040, EXT-051.

### FEAT-003 — Claude exact limits via statusline bridge
- **Implementation:** `install_bridge_plugin` writes `ai_arsenal_bridge.py`; the third-party `statusline-toolkit` loads it, and it writes the telemetry JSON. `set_claude_bridge` toggles it. A `notify` watcher gives the fast path.
- **Tests:** `bridge_keeps_known_limits_when_a_new_session_has_none` (runs real Python and passes silently if Python is missing), `active_claude_window_calculates_remaining`, `expired_claude_window_resets_safely`, `limits_hint_depends_on_the_status_line_in_use`.
- **Limitations:**
  - PARTIAL, because the app cannot tell whether the toolkit is actually loading the plugin ("installed" = file exists).
  - The file is overwritten on every startup if it differs.
  - Unlinking leaves the old telemetry in place.
- **EXT:** EXT-016, EXT-027, EXT-048.

### FEAT-004 — Claude local telemetry
- **Implementation:** an incremental `~/.claude/projects/**/*.jsonl` scan with streaming dedupe, a JSONL cache, and parallel reads. It reports rolling 5 h / 7 d tokens, last model, and a 7-day series.
- **Tests:** deduplication, truncated-line hold-back, the 7-day series, and cache throttle and round-trip.
- **Limitations:** the directory-mtime fast path may miss appends to old files (SUSPECTED); `CLAUDE_CONFIG_DIR` is not honoured; the cache location is nonstandard on macOS.
- **EXT:** EXT-050.

### FEAT-005 — Freshness badge
- **Implementation:** `describe_limit_freshness` produces LIVE QUOTA (<15 min), "SEEN n AGO" with a date, LAST KNOWN, or RESET READY.
- **Tests:** `old_limits_are_not_labelled_live`.
- **Limitations:** the label changes, but alerts, reminders and the tray still use stale readings.
- **EXT:** EXT-027.

### FEAT-006 — Live API balance cards
- **Implementation:** `balances.rs` calls DeepSeek `/user/balance` and OpenRouter `/api/v1/credits` over HTTPS, then adds `deepseek-api` / `openrouter-api` provider cards. Peaks are persisted. Keys are set in Settings → CLIs & Data.
- **Tests:** `deepseek_gauge_never_rises_while_spending`.
- **Limitations:**
  - Every poll makes the calls, with no backoff on errors.
  - The parser diverges from Vault sync's.
  - Hide, Retry and Refresh on these cards do nothing.
  - A locked Linux keyring silently hides the cards.
- **EXT:** EXT-031, EXT-032, EXT-038, EXT-042, EXT-005, EXT-011.

### FEAT-007 — CLI discovery and path overrides
- **Implementation:** `resolve_cli_binary` (override, cache, candidates, augmented PATH), `validate_cli_path`, `browse_cli_path`, `collect_cli_diagnostics`, and the Settings path inputs (260 ms validation debounce).
- **Tests:** `expands_tilde_prefix_to_home_dir`, `resolve_cli_binary_prefers_non_empty_override`.
- **Limitations:** PARTIAL, because Windows children get no PATH augmentation. The override is never validated on the backend. Save shows success even when the write fails.
- **EXT:** EXT-025, EXT-001.

### FEAT-008 — Polling
- **Implementation:** `spawn_background_poller`, `poll_once_inner`, `refresh_provider`, `poll_single_provider`, smart polling (2× when hidden and calm), failure backoff (≤600 s), and a catch-up on flyout open.
- **Tests:** `failing_provider_backs_off_but_never_beyond_ten_minutes`.
- **Limitations:** "calm" is rarely reached; single-provider refreshes advance `last_poll_at`; `refresh_now` waits behind a running full poll.
- **EXT:** EXT-018, EXT-046.

### FEAT-009 — Last good reading
- **Implementation:** `merge_provider_snapshot` keeps the last good groups and metrics on failure, with `last_ok_at`; the UI shows a stale banner.
- **Tests:** `failed_fetch_keeps_the_last_good_reading`.
- **EXT:** EXT-027.

### FEAT-010 — Threshold alerts
- **Implementation:** `next_alert_level`, with hysteresis of warn + 5. Levels are saved in `alert_levels.json`. One sound per batch; one notification per bucket.
- **Tests:** `low_alerts_fire_once_and_quota_back_only_after_running_low`, `sent_alert_levels_survive_a_restart`.
- **Limitations:** delivery failures are invisible; stale Claude readings can fire alerts; the restart test touches the real key store.
- **EXT:** EXT-037, EXT-027, EXT-048, EXT-015.

### FEAT-011 — Quota-back alerts
- **Implementation:** fires when remaining ≥ 80 % or the reset has passed, after a Low alert.
- **Tests:** shared with FEAT-010.
- **EXT:** EXT-037.

### FEAT-012 — Reset reminders
- **Implementation:** `collect_all_expiring_quotas` and `evaluate_reset_reminders_for_items`, with milestones at 24 h and 12 h, then hourly. Vault leads are 24/48/72 h. State is kept in `notification_state.json`.
- **Tests:** 6 tests: milestones, the 72 h lead, the sequence, 5 h windows ignored, jitter, and grouping.
- **Limitations:** the long-window rule is duplicated in the UI; comments say "24h".
- **EXT:** EXT-004, EXT-029, EXT-037.

### FEAT-013 — Snooze, quiet hours, muting
- **Implementation:** `snooze_alerts` (≤24 h), `is_in_quiet_hours`, `muted_providers`, `muted_reset_cycles` (±30 min), the tray Snooze 2h item, and the palette snooze commands.
- **Tests:** `snooze_and_provider_ordering_work_as_expected`, `muting_covers_one_provider_or_one_reset_cycle`. Quiet hours are untested.
- **Limitations:**
  - Snooze shows success even after a failure.
  - `update_settings` accepts an unbounded `snooze_until`.
  - The mute tolerance is duplicated in TS.
  - Palette snooze labels go stale.
- **EXT:** EXT-001, EXT-044, EXT-023, EXT-002.

### FEAT-014 — Tray presentation
- **Implementation:** `render_quota_tray_icon` (follows the user's thresholds), `find_tray_metric`, `build_menu_bar_title`, a tooltip ≤127 UTF-16 units, and `TrayRenderCache`.
- **Tests:** tooltip limit, used-up pools, prepaid exclusion, unknown readings.
- **Limitations:** `lowest_*-api` options fall back silently to lowest_all; the tooltip text is static until the first update.
- **EXT:** EXT-007, EXT-005.

### FEAT-015 — Tray menu toggles
- **Implementation:** the `on_menu_event` Notifications/Sound/Reset Reminders blocks (near-identical), Snooze (delegates to `snooze_alerts`), Autostart, and Quit (which duplicates `quit_app`).
- **Limitations:** a failed save returns silently; a stale UI write can revert a toggle.
- **EXT:** EXT-002, EXT-008, EXT-024.

### FEAT-016 — Flyout window
- **Implementation:** `position_flyout_window` (tray rect, work area, panel detection), blur-hide with a 260 ms debounce, pin, height presets 540/660/780, and a second positioning pass on Linux.
- **Tests:** `flyout_is_placed_by_its_real_size_even_before_it_was_shown`.
- **Limitations:** GNOME provides no tray rect; pin success is reported even after a failure.
- **EXT:** EXT-025, EXT-001, EXT-002.

### FEAT-017 — Mini HUD
- **Implementation:** `set_mini_mode` (172–310 px), `App.handleToggleMiniMode`, and a reduced Live layout.
- **Limitations:**
  - IPC runs inside a state updater (twice in dev StrictMode).
  - The height is below the configured `minHeight` 480 (SUSPECTED clash).
  - README says 440×196, but the height is 256 with more than 3 providers.
- **EXT:** EXT-047, EXT-054, EXT-009.

### FEAT-018 — Global hotkey
- **Implementation:** `register_global_shortcut` and `swap_global_shortcut`, which register before saving and roll back; the Settings pills and recorder.
- **Limitations:** a boot-time registration failure is silent; **a conflict error is replaced by a success toast**.
- **EXT:** EXT-001, EXT-008.

### FEAT-019 — Start at login
- **Implementation:** `set_autostart` (LaunchAgent on macOS, `--minimized`) and the tray item.
- **Limitations:** the UI rolls back the toggle but still says "enabled"; the tray failure is silent.
- **EXT:** EXT-001.

### FEAT-020 — Themes
- **Implementation:** obsidian/midnight/glass/light/system (plus cyber); `set_window_theme` (Windows DWM); HudWindow vibrancy on macOS; Acrylic on Windows 11; palette live preview.
- **Limitations:** the macOS config sets `transparent:true` with the private API disabled, so vibrancy may be inert (SUSPECTED); the palette theme change always reports success.
- **EXT:** EXT-047, EXT-001, EXT-002.

### FEAT-021 — Command palette
- **Implementation:** `CommandPalette.tsx`, AND-of-words search, grouped commands, theme preview.
- **Limitations:**
  - Provider hints only for 1–3, while App accepts 1–5.
  - A quick-log match replaces all results.
  - Commands routed through `handleUpdateSettings` always report success.
- **EXT:** EXT-001, EXT-005.

### FEAT-022 — Quick log
- **Implementation:** `parseQuickLog` (spend, top-up, set) → `App.handleQuickLog` → `update_manual_service_value`. It reports its result correctly.
- **Tests:** 4 in `quickLog.test.ts`.
- **Limitations:** fuzzy substring match on the card name.

### FEAT-023 — Keyboard navigation
- **Implementation:** `App.tsx` keydown: mod+K/1/2/3/,/R/P/M/Shift+C, Esc, bare 1–5/0.
- **Limitations:** mod shortcuts fire inside inputs.

### FEAT-024 — Toasts and notices
- **Implementation:** a single toast slot (undo 5.5 s, error 5 s, success 3.4 s, import 10 s) and a `notices` banner with `dismiss_notices`.
- **Limitations:** a single slot means the last write wins (the cause of EXT-001); `key={notice}` collides when notices repeat.
- **EXT:** EXT-001.

### FEAT-025 — Error boundary
- **Implementation:** `ErrorBoundary.tsx` offers Reload, Copy details and Hide.
- **Limitations:** no `componentDidCatch`, no logging.
- **EXT:** EXT-008.

### FEAT-026 — Usage history & analytics
- **Implementation:** `history.jsonl` (append plus compaction), `compute_burn_rates`, `bucket_history`, `get_bucket_history` (1–168 h), `clear_usage_history` / `restore_usage_history` with an undo toast.
- **Tests:** 10 storage tests (dedupe, caps, downsampling, burn rate, the clear-vs-stale revision).
- **Limitations:**
  - The clear-vs-poll race is reduced but still present.
  - Restore drops samples taken since the clear.
  - The 0.15 %/h constant is duplicated across layers.
  - The full history is cloned on every delta.
- **EXT:** EXT-014, EXT-013, EXT-023, EXT-024, EXT-012.

### FEAT-027 — Tactical Advisor
- **Implementation:** `TacticalAdvisor.tsx`, with "low" based on the user's warn %.
- **Limitations:** its own constants (reserve ≥0.45, hot >0.5 %/h and <2.2 h) and its own short names.
- **EXT:** EXT-003, EXT-005.

### FEAT-028 — Reset Horizon
- **Implementation:** `ResetHorizon.tsx`, a 7-day log-scale timeline. The collapsed state is kept in localStorage.
- **Limitations:** urgent is ≥10 %, independent of settings; long windows are `weekly|monthly|7d` only.
- **EXT:** EXT-003, EXT-004, EXT-045.

### FEAT-029 — Vault cards
- **Implementation:** `ManualServicesTab.tsx` (10 presets, drawer, filters, drag or ↑/↓ reorder); `upsert_manual_service`, `reorder_manual_services`, `delete_manual_service`, `restore_manual_service`.
- **Tests:** backup sanitizer, `deleted_card_keys_wait_for_undo_and_restored_cards_keep_theirs`.
- **Limitations:**
  - **The drawer closes after a failed save,** and an API-key success can mask the save error.
  - An unknown-id upsert returns Ok.
  - Restore bypasses sanitizers.
  - Delete has no confirmation (undo toast only).
- **EXT:** EXT-030, EXT-026, EXT-044, EXT-003, EXT-043.

### FEAT-030 — Vault cadence and spend
- **Implementation:** `next_reset_step`, `advance_reset_timestamp`, `renew_service`, `process_manual_service_resets`, and monthly spend in `apply_balance_reading`.
- **Tests:** 5 cadence and spend tests, plus lock ordering (`scheduled_reset_waits_for_a_vault_edit_and_keeps_both`).
- **Limitations:** `reset_at` and `next_reset_at` are redundant and read in opposite orders.
- **EXT:** EXT-045.

### FEAT-031 — Vault reminders, check-ins, low-balance alert
- **Implementation:** `evaluate_manual_reminders_now`, stale check-in nudges (`stale_checkins.json`), `check_manual_service_alert`.
- **Tests:** `manual_ai_credits_trigger_24h_and_hourly_reset_reminders`.
- **Limitations:** PARTIAL, because the low-balance alert is evaluated only on edit or sync, never on a poll. There are five "expiring" definitions across the UI and backend.
- **EXT:** EXT-045.

### FEAT-032 — Vault API balance sync
- **Implementation:** `sync_manual_service_by_id` and `fetch_manual_api_balance` (DeepSeek/OpenRouter), running after every full poll plus "Sync now".
- **Tests:** `deepseek_balance_keeps_its_currency`, spend tests.
- **Limitations:**
  - Each sync rewrites `manual_services.json` and its `.bak`.
  - The client diverges from `balances.rs`.
  - Error snippets are persisted in `last_sync_error`.
- **EXT:** EXT-036, EXT-032, EXT-030, EXT-031, EXT-043.

### FEAT-033 — Secure API key storage
- **Implementation:** `manual_sync.rs::{store_api_key, load_api_key, delete_api_key}` — macOS `security -i` (stdin), Windows DPAPI files, Linux `linux_secrets.rs`; a process memory cache.
- **Tests:** `windows_dpapi_roundtrips_secret_without_powershell` (Windows only), `keyring_round_trip` (Linux, ignored). **None run on macOS.**
- **Limitations:**
  - No timeouts on `security` calls.
  - A Linux timeout abandons the thread.
  - A Windows save can delete the old key first.
  - A key is stored for a non-existent card id.
  - The macOS Keychain ACL is not analysed.
- **EXT:** EXT-042, EXT-043, EXT-052, EXT-053, EXT-011, EXT-039, EXT-041.

### FEAT-034 — Backup
- **Implementation:** `export_backup_json`, `export_backup_to_downloads`, `browse_backup_json`, `preview_backup_json`, `import_backup_json`, `undo_backup_import`, `BackupPreviewCard.tsx`.
- **Tests:** `backup_preview_lists_every_kind_of_change`, `sanitize_backup_rejects_unsupported_version`, `sanitize_backup_clamps_and_deduplicates_services`.
- **Limitations:**
  - **Import keeps plaintext `*ApiKey` values from a hand-edited file, and the preview hides them.**
  - The undo record is consumed even when the undo is refused.
  - A late undo loses API keys.
  - The snapshot is taken outside the lock.
- **EXT:** EXT-033, EXT-034, EXT-044.

### FEAT-035 — Sound engine and test alerts
- **Implementation:** `sound.rs` (one worker, chime/ping/radar/system), `play_test_sound`, `send_test_notification`.
- **Tests:** 4 synthesis tests (one Linux only).
- **Limitations:**
  - Playback failures are silent.
  - "Test Alert" shows success even when blocked.
  - The plugin discards delivery errors.
  - The Windows system style ignores volume.
- **EXT:** EXT-001, EXT-037, EXT-008.

### FEAT-036 — Settings Studio
- **Implementation:** `SettingsTab.tsx` (General / Alerts & Sound / CLIs & Data) and `DualRangeBar.tsx`; `update_settings`, `clean_settings`.
- **Tests:** `clean_settings_sanitizes_sound_and_reset_reminder_options`.
- **Limitations:**
  - **11 actions show success after a failure.**
  - Full-object writes from props.
  - One settings write per `DualRangeBar` keypress.
  - The threshold editor is disabled while notifications are off.
  - API key drafts are cleared on failure.
  - Hardcoded version label.
- **EXT:** EXT-001, EXT-002, EXT-030, EXT-009, EXT-006, EXT-054.

### FEAT-037 — Crash-safe storage
- **Implementation:** `write_json_atomic`, `load_json_with_recovery`, settings field repair, Vault row repair, and notices.
- **Tests:** corrupt primary recovered from `.bak`, one bad setting, malformed Vault row (set aside or recovered).
- **Limitations:** the repair paths overwrite `.bak` with the malformed primary; quarantine files are never cleaned up.
- **EXT:** EXT-035.

### FEAT-038 — Copy fleet status
- **Implementation:** `format.ts` fleet report, mod+Shift+C, and a palette command.
- **Tests:** yes (`format.test.ts`).

### FEAT-039 — Browser demo mode
- **Implementation:** `demoData.ts`, `isBrowserDemoMode()` (no Tauri and `?demo=1`), 39 branches in `api.ts`.
- **Limitations:** ships in the production bundle (VERIFIED); import, undo and clear are no-ops; a Windows path is returned on all OSes.
- **EXT:** EXT-019.

### FEAT-040 — Linux install script
- **Implementation:** `scripts/install-linux.sh` (`npm ci`, `tauri build`, install into `~/.local`, `.desktop` entry, icons, uninstall).
- **Limitations:**
  - `pkill -x ai-arsenal` is broad.
  - The icon directory is probably wrong.
  - Uninstall leaves the cache, keys and bridge behind.
  - No tests and no Linux CI.
- **EXT:** EXT-049, EXT-039.

### FEAT-041 — Showcase and icon scripts
- **Implementation:** `capture-showcase.mjs` (rewrites 10 `docs/assets` files; needs Chrome and ffmpeg) and `generate-icons.mjs` (writes `src-tauri/icons/*`).
- **Limitations:** the ICNS slot sizes may be wrong (SUSPECTED); `hero-banner.svg` is unreferenced; asset churn in history.
- **EXT:** EXT-020.

### FEAT-042 — Legacy data-dir migration
- **Implementation:** `storage.rs::migrate_legacy_dir_if_needed` copies from `com.aiarsenal.app`.
- **Limitations:** likely dormant; its file list omits 5 newer state files.
- **EXT:** EXT-021.

### FEAT-043 — Legacy plaintext key migration
- **Implementation:** `AppState::new` moves `deepseek_api_key` / `openrouter_api_key` from settings into the OS store.
- **Limitations:** the fields stay in the schema, and backup import can re-introduce them.
- **EXT:** EXT-033, EXT-041.

## B4. Traceability (feature → persistence → tests → untested)

| FEAT | Persistence | Tests (passing at baseline) | Untested critical path |
| :--- | :--- | :--- | :--- |
| 001 | `last_snapshot.json` | 3 | mapping inside `fetch_antigravity` |
| 002 | — | 1 | RPC framing, reconnect, window labels |
| 003 | bridge `.py`, telemetry JSON | 4 | install / upgrade / remove |
| 004 | JSONL cache | 5 | mtime fast path |
| 006 | `balance_peaks.json` | 1 | OpenRouter parse, live snapshot path |
| 008 | — | 1 | poller loop, smart-polling "calm" |
| 010–012 | `alert_levels.json`, `notification_state.json` | 9 | `finish_refresh` end to end |
| 013 | settings | 2 | quiet hours |
| 015 | settings | 0 | all |
| 018, 019, 036 | settings / OS | 1 | every UI action and its feedback |
| 026 | `history.jsonl` | 10 | append / compaction path, clear-vs-poll |
| 029–032 | `manual_services.json`, `pending_key_deletes.json`, `stale_checkins.json` | 9 | upsert / delete / sync commands, UI |
| 033 | OS key store | 0 on macOS | macOS Keychain |
| 034 | settings + Vault | 3 | `apply_backup`, undo |
| 037 | `.bak`, quarantine | 4 | `.bak` overwrite on repair |

## B5. Gaps

| Gap | Features | EXT |
| :--- | :--- | :--- |
| Success reported after failure | 007, 013, 016–021, 029, 035, 036 | EXT-001, EXT-030 |
| Stale full-object settings writes | 013, 015, 016, 020, 036 | EXT-002 |
| No UI, IPC or command tests | all UI features | EXT-022 |
| Provider-specific UI actions offered for providers that do not support them | 006 | EXT-038 |
| Network calls without backoff | 006, 032 | EXT-031 |
| No Linux build gate | 033 (Linux), 040 | EXT-039 |

## B6. User journeys

- **J-1 First run:** the app launches into the tray. Providers are detected. Cards appear, or error cards with "CLI Settings" / "Hide" buttons. FEAT-001, 002, 004, 007, 016.
- **J-2 Running low:** a poll takes a bucket ≤ warn %. A Low notification fires with a sound, and the tray ring turns amber. Later, "Quota back". FEAT-010, 011, 014, 035.
- **J-3 Unused quota before reset:** a weekly window has ≥ min % left at 24 h. Reminders fire at 24 h, 12 h, then hourly. The user snoozes or mutes the cycle. FEAT-012, 013.
- **J-4 Track a paid service:** the user adds a card from a preset, logs spend with the slider or quick log, and links an API key for auto-sync. Reminders fire before the reset. FEAT-022, 029–033.
- **J-5 Change settings:** the user picks a taken hotkey. **Today they see "Hotkey set"** even though the backend refused it (EXT-001). FEAT-018, 036.
- **J-6 Move machines:** the user exports a backup, imports it on the new machine after a preview, and may undo. FEAT-034.
- **J-7 Live balances:** the user enters a DeepSeek key in Settings. A live card appears and updates each poll over HTTPS. FEAT-006, 033.

## B7. Maintenance contract

- Add a `FEAT-*` entry in the same change as any new user-visible capability. Never renumber or reuse ids.
- Change a verification status only with evidence: a test name plus a passing run, with its commit.
- Keep the EXT back-references symmetric with [EXTERNALITIES.md](EXTERNALITIES.md).
