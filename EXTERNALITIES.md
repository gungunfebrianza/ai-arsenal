# AI Arsenal — Engineering Externalities & Reconciliation Registry

> **Document type:** Investigation and decision registry (Phase 0 re-baseline). **It does not authorize deletion, refactoring, or any code change.** A "REMOVE CANDIDATE" disposition is not permission to delete.
> **Companion documents:** [ARCHITECTURE.md](ARCHITECTURE.md) (`SYS-*`, flows, invariants) · [FEATURES.md](FEATURES.md) (`FEAT-*`).
> **Authoritative for:** `EXT-*` findings, dispositions, priorities, value analysis, roadmap.

| Field | Value |
| :--- | :--- |
| Baseline | `429030f`, `main`, equal to `origin/main` (fetched first) |
| Investigation date | 2027-01-02 |
| Scope, exclusions, checks executed | See [ARCHITECTURE.md](ARCHITECTURE.md#checks-executed-at-baseline-429030f-macos-host) |

**Working definition:** an *engineering externality* is an extra maintenance cost, operational risk, resource consumption, integration gap or unintended consequence created by an implementation decision.

**Id continuity:** `EXT-001…EXT-030` were first recorded in a draft audit of stale commit `9abca88`. That draft was never merged. The ids keep their meaning, and each entry states its status **as observed at `429030f`**. The draft marked EXT-001, EXT-002 and EXT-030 "REMEDIATED", but that applied only to the unmerged branch, so the claim is **CONTRADICTED for `main`**. New findings start at EXT-031.

## Executive Summary

- **54 findings** at `429030f`. Status after Phase 1 (`9486ec1`) and Phase 2 (`a226517`) merged to `main`: **44 OPEN**, 1 **INVESTIGATING** (EXT-053), 5 **REMEDIATED** (EXT-001, 002, 034, 043, 052) and 4 **VERIFIED CLOSED** (EXT-015 upstream; EXT-030 in Phase 1; EXT-033, 035 in Phase 2).
- **Phases 3–9 implementation pass (branch `phases-3-to-9-remediation`, commits `f4bd4b0`, `fc89000`, `c201537`, pending merge to `main`):** fixes and tests have been implemented for 37 additional entries across Verification & CI (EXT-014, 022, 039, 048, 051), Network & Disk (EXT-013, 031, 032, 036, 041, 042), Provider Contract & Policies (EXT-003, 004, 005, 006, 007, 012 TSV, 023, 038, 045), Observability & Hardening (EXT-008, 016, 017, 027, 037, 050, 054), Structural & Validation (EXT-024 dedup, 026, 044, 046), Documentation (EXT-009, 021, 025, 029), and Safe Removal / Isolation (EXT-010, 011, 019, 020, 047, 049). Per the lifecycle rule, these stay `OPEN (fix pending merge)` until merged to `main`.
- **Remaining decisions / cross-OS follow-ups:** EXT-053 (Keychain ACL vs signed Security framework), EXT-028 (release/signing/updater pipeline), EXT-040 (Windows `.cmd` grandchild process job object), EXT-012 (bucket-id prefix migration), EXT-018 (manual refresh queueing measurement), and EXT-024 (full module split of `lib.rs`/`monitor.rs`).
- **Progress:** Phase 1 merged in `9486ec1` (PR #2). Phase 2 merged in `a226517` (PR #3). Phases 3–9 implemented and verified locally (Vitest 35/35, `tsc` + Vite build OK, `cargo test --lib` 94 passed / 3 ignored, `cargo clippy --all-targets -- -D warnings` 0 warnings). See [C8](#c8-reconciliation-roadmap).

### Counts

**By priority:** P0 0 · P1 1 · P2 13 · P3 32 · P4 7 · closed upstream before the baseline 1 (EXT-015). Priorities are as assessed at `429030f`; EXT-030 (P2) has since been closed.

**By confidence:** High 32 · Medium 20 · Low 2 (EXT-053 moved from Low to Medium in Phase 2).

**By primary category:**

| Category | Count | IDs |
| :--- | :---: | :--- |
| 1 Dead code candidates | 2 | EXT-020, EXT-021 |
| 2 Orphaned functionality | 1 | EXT-038 |
| 3 Scattered functionality | 5 | EXT-003, EXT-005, EXT-015, EXT-044, EXT-045 |
| 4 Redundancy | 4 | EXT-004, EXT-006, EXT-023, EXT-032 |
| 5 Architectural drift | 7 | EXT-002, EXT-012, EXT-014, EXT-024, EXT-046, EXT-047, EXT-054 |
| 6 Experimental residue | 1 | EXT-019 |
| 7 Dependency waste | 1 | EXT-010 |
| 8 Verification debt | 4 | EXT-022, EXT-039, EXT-048, EXT-051 |
| 9 Documentation debt | 2 | EXT-009, EXT-029 |
| 10 Resource waste | 4 | EXT-013, EXT-018, EXT-036, EXT-041 |
| 11 Operational & maintenance liabilities | 23 | EXT-001, 007, 008, 011, 016, 017, 025, 026, 027, 028, 030, 031, 033, 034, 035, 037, 040, 042, 043, 049, 050, 052, 053 |
| 12 Stranded engineering investment | 0 primary | Secondary aspect of EXT-016 (bridge depends on an undetected loader) and EXT-028 (polished app, no distribution) |

### Priority index

| ID | Title | Pri | Conf | Disposition | Status (at `429030f` unless noted) |
| :--- | :--- | :---: | :---: | :--- | :--- |
| EXT-001 | Success toast replaces the error after failed actions | P1 | High | REFACTOR | **REMEDIATED** in `9486ec1` |
| EXT-002 | Full-object settings writes from stale snapshots | P2 | Medium | REFACTOR | **REMEDIATED** in `9486ec1` (concurrent `AppState` test pending merge) |
| EXT-005 | Provider identity hardcoded across layers | P2 | High | CONSOLIDATE | OPEN (fix pending merge) |
| EXT-006 | Hand-maintained TS ↔ Rust contract | P2 | High | CONSOLIDATE | OPEN (shared defaults & tests pending merge) |
| EXT-008 | No logging; 158 discarded results; swallowed UI errors | P2 | High | COMPLETE INTEGRATION | OPEN (rotating `logging.rs` + critical paths pending merge) |
| EXT-016 | Statusline bridge silently overwritten; loader not verified | P2 | High | COMPLETE INTEGRATION | OPEN (managed marker + unlink cleanup pending merge) |
| EXT-022 | No UI, IPC-command or async-path tests | P2 | High | COMPLETE INTEGRATION | OPEN (21 new Rust/UI tests pending merge) |
| EXT-024 | Low-cohesion `lib.rs`/`monitor.rs`; duplicated blocks already diverged | P2 | High | REFACTOR | OPEN (diverged clones unified pending merge; file split deferred) |
| EXT-030 | Vault editor closes and discards input after a failed save | P2 | High | REFACTOR | **VERIFIED CLOSED** in `9486ec1` |
| EXT-031 | Balance endpoints called every poll with no backoff | P2 | High | REFACTOR | OPEN (fix pending merge) |
| EXT-032 | Two divergent clients for the same balance APIs | P2 | High | CONSOLIDATE | OPEN (fix pending merge) |
| EXT-033 | Backup import accepts plaintext API keys; preview hides them | P2 | High | REFACTOR | **VERIFIED CLOSED** in `a226517` |
| EXT-038 | Hide/Retry/Refresh on API-balance cards do nothing but report success | P2 | High | REFACTOR | OPEN (fix pending merge) |
| EXT-039 | No Linux CI; no lint gates | P2 | High | COMPLETE INTEGRATION | OPEN (fix pending merge) |
| EXT-003 | Health thresholds still hardcoded in advisor / horizon / slidebar | P3 | High | CONSOLIDATE | OPEN (fix pending merge) |
| EXT-004 | Divergent "long reset window" rules | P3 | High | CONSOLIDATE | OPEN (fix pending merge) |
| EXT-007 | Tray-metric options the backend cannot resolve | P3 | High | REFACTOR | OPEN (fix pending merge) |
| EXT-009 | README claims contradicted or unverified | P3 | High | DOCUMENT | OPEN (fix pending merge) |
| EXT-010 | Unused JS plugin packages; capabilities exceed use | P3 | High | REMOVE CANDIDATE | OPEN (fix pending merge) |
| EXT-011 | Content-Security-Policy disabled | P3 | Medium | INVESTIGATE | OPEN (strict CSP pending merge) |
| EXT-012 | Bucket ids as global keys; TSV heuristic | P3 | Medium | REFACTOR | OPEN (TSV heuristic fixed pending merge; id migration deferred) |
| EXT-014 | Clear-history vs poll race | P3 | Medium | INVESTIGATE | OPEN (fix pending merge) |
| EXT-017 | Codex child: sync-shutdown gap, hidden-but-alive, version literal | P3 | Medium | INVESTIGATE | OPEN (fix pending merge) |
| EXT-020 | Dead-code and residue candidates | P3 | High | REMOVE CANDIDATE | OPEN (fix pending merge) |
| EXT-023 | Duplicated forecasting and tolerance constants | P3 | High | CONSOLIDATE | OPEN (fix pending merge) |
| EXT-025 | Platform asymmetry (Windows PATH, GNOME tray rect) | P3 | Medium | DOCUMENT | OPEN (platform matrix in README, pending merge) |
| EXT-026 | Vault upsert of unknown id returns Ok; no delete confirm | P3 | High | REFACTOR | OPEN (unknown id now errors, pending merge) |
| EXT-027 | Stale Claude readings still drive alerts, reminders and tray | P3 | Medium | REFACTOR | OPEN (fix pending merge) |
| EXT-034 | Import undo consumed on refusal; late undo loses keys; checks race | P3 | Medium | REFACTOR | **REMEDIATED** in `a226517` |
| EXT-035 | Repair paths overwrite `.bak` with the malformed primary | P3 | High | REFACTOR | **VERIFIED CLOSED** in `a226517` |
| EXT-036 | Linked Vault sync rewrites `manual_services.json` + `.bak` every poll | P3 | High | REFACTOR | OPEN (fix pending merge) |
| EXT-037 | Notification delivery failures are unobservable | P3 | Medium | INVESTIGATE | OPEN (permission state surfaced pending merge) |
| EXT-040 | Windows `.cmd` shims may orphan grandchild processes | P3 | Medium | INVESTIGATE | OPEN (requires Windows validation) |
| EXT-041 | Blocking key-store and diagnostics work on the main thread at startup | P3 | Medium | MEASURE | OPEN (off-main-thread hydration pending merge) |
| EXT-042 | Linux keyring: abandoned threads, uncached misses, cards silently hidden | P3 | Medium | REFACTOR | OPEN (fix pending merge) |
| EXT-043 | Key stored for a non-existent card; key deleted before the Vault save | P3 | High | REFACTOR | **REMEDIATED** in `a226517` |
| EXT-044 | Input validation gaps and divergent card sanitizers | P3 | High | CONSOLIDATE | OPEN (fix pending merge) |
| EXT-045 | Five definitions of "expiring"; redundant `reset_at`/`next_reset_at` | P3 | High | CONSOLIDATE | OPEN (fix pending merge) |
| EXT-046 | Single-provider refreshes advance `last_poll_at` | P3 | High | REFACTOR | OPEN (fix pending merge) |
| EXT-047 | macOS transparency config contradicts itself; Mini HUD below `minHeight` | P3 | Low | INVESTIGATE | OPEN (config deduplicated & `minHeight: 172` pending merge) |
| EXT-048 | Rust tests touch the real key store and home directory | P3 | High | REFACTOR | OPEN (fix pending merge) |
| EXT-049 | Linux install script hazards | P3 | Medium | REFACTOR | OPEN (fix pending merge) |
| EXT-050 | Claude scan: possible missed appends, `CLAUDE_CONFIG_DIR` ignored, cache location | P3 | Low | INVESTIGATE | OPEN (fix pending merge) |
| EXT-051 | Codex window labelling and strict integer contract | P3 | Medium | INVESTIGATE | OPEN (fix pending merge) |
| EXT-053 | Keychain items created via `/usr/bin/security`: ACL exposure unanalysed | P3 | Medium | INVESTIGATE | INVESTIGATING (needs product decision) |
| EXT-054 | Frontend state edge cases: gate bypass, IPC in state updaters | P3 | Medium | INVESTIGATE | OPEN (fix pending merge) |
| EXT-013 | History clone per delta; unchanged snapshot rewritten every 5 min | P4 | Medium | MEASURE | OPEN (fix pending merge) |
| EXT-018 | Manual refresh waits behind a running full poll | P4 | Medium | MEASURE | OPEN (largely fixed) |
| EXT-019 | Demo-mode code and fixtures in the production bundle | P4 | High | ISOLATE | OPEN (lazy-split chunk pending merge) |
| EXT-021 | Dormant legacy data-dir migration with a stale file list | P4 | Medium | RETAIN | OPEN (documented pending merge) |
| EXT-028 | No release, signing or update pipeline; floating toolchain | P4 | High | INVESTIGATE | OPEN (needs product decision) |
| EXT-029 | Comment and label drift | P4 | High | DOCUMENT | OPEN (fix pending merge) |
| EXT-052 | Windows key save can delete the previous key | P4 | Medium | REFACTOR | **REMEDIATED** in `a226517` |
| EXT-015 | Threshold-alert dedup not persisted | — | High | — | **VERIFIED CLOSED** upstream |

---

## C1–C3. Externality Registry

Template for every entry: Category · Description · Evidence (`path:line` at `429030f`) · SYS / FEAT · Evidence class · Counterevidence · Confidence · Consequence if unchanged · Risk of modification · Disposition · Required verification · Effort (S / M / L) · Priority · Status.

### EXT-001 — Success toast replaces the error after failed actions
- **Category:** 11 Operational liability.
- **Description:**
  - `handleUpdateSettings` (`App.tsx:459-489`) catches IPC errors, calls `reportError`, and resolves `void`.
  - So do `handleRefresh`, `handleSnoozeAlerts`, `handlePlayTestSound`, `handleSendTestAlert`, `handleToggleAutostart` and `handleToggleClaudeBridge`. `runPayloadAction` returns `boolean` (`:414-426`), but those handlers discard it.
  - Callers then call `reportSuccess` without checking. The toast has a single slot (`:185`, `:219-233`), so **the success message replaces the error**.
- **Evidence:**
  - App-internal (re-read by the author): `handleSetTheme` `:541-547`, `handleSetWindowHeight` `:549-558`, `handleToggleSmartPolling` `:560-571`, `handleToggleNotifications` `:588-595`, `handleToggleSound` `:597-604`, `handleHideProvider` `:616-634`.
  - SettingsTab: hotkey recorder `:341-342`, hotkey pills `:786-794`, agy/codex path Save `:456-457` / `:477-478`, autostart `:642-647`, snooze `:879-894`, Test Sound `:1164-1171`, Reset/Test Alert `:1182-1207`, Re-scan `:1227-1230`, Claude bridge `:1324-1331`.
  - The backend returns real errors on these paths: hotkey conflict `lib.rs:1161`, autostart `:1293`, bridge `:2297`, notifications `:2392`.
- **SYS / FEAT:**
  - SYS: SYS-016, SYS-019.
  - FEAT: FEAT-007, 013, 016, 018, 019, 020, 021, 024, 035, 036.
- **Evidence class:** OBSERVED (code trace; not reproduced at runtime).
- **Counterevidence:** Some paths are correctly gated on `ok`:
  - live and per-card API key saves (`:573-586`, `:890-902`), sync, delete, clear history (`:914-927`) and import;
  - App rolls back the autostart and bridge toggle state, but still shows the success text.
- **Confidence:** High.
- **Consequence:** The user believes a hotkey, login item, bridge, path, theme, or notification state was applied when it was not, which misleads support and self-diagnosis.
- **Risk of modification:** Low (handlers return `boolean`; callers gate).
- **Disposition:** REFACTOR.
- **Required verification:** App-level component test with a rejecting `invoke`, asserting the error toast stays and no success appears for each action; a manual taken-hotkey check on macOS, Windows and Linux.
- **Effort:** S–M. **Priority:** P1. **Status:** **REMEDIATED** in `9486ec1` (PR #2, fix commit `4a0d73a`, merged 2027-01-02; CI passed on macOS and Windows). The handlers now resolve `boolean`, and every success message is gated on it. Verified by 11 failing-then-passing cases in `src/App.feedback.test.tsx` (8 Settings actions, 2 palette commands, plus the Vault key chain) and a success control. **Outstanding for VERIFIED CLOSED:** a manual taken-hotkey check on macOS, Windows and Linux.

### EXT-002 — Full-object settings writes from stale snapshots
- **Category:** 5 Architectural drift.
- **Description:**
  - The UI builds `{...settings, ...partial}` from props or `data.settings` and sends it to `update_settings`, which replaces everything (`lib.rs:1134-1200`, `guard.settings = cleaned`). Only the legacy API keys are carried over (`:1144-1147`).
  - Other writers change settings server-side: the tray toggles (`lib.rs:2768-2881`, which now read the latest state under `write_lock`), `snooze_alerts`, `set_live_api_key`, and `apply_backup`.
  - A UI write built before any of those reverts them.
  - `pendingSettingsCountRef` (`App.tsx:203-216`) masks incoming events while a write is in flight. It does not prevent the revert.
- **Evidence:** `SettingsTab.tsx:321-326`; `App.tsx:491-496` (pin), `:541-634` (theme, height, polling, notifications, sound, hide), `:812-835` (mute provider and cycle); `api.ts:105`. `DualRangeBar.tsx:124` writes once per keypress.
- **SYS / FEAT:** SYS-002, 005, 016, 019 · FEAT-013, 015, 016, 020, 036.
- **Evidence class:** OBSERVED API; lost update INFERRED (timing-dependent).
- **Counterevidence:** The window of staleness is short, since events refresh `data` between actions.
- **Confidence:** Medium.
- **Consequence:** A tray toggle, snooze, or mute is occasionally and silently reverted.
- **Risk of modification:** Medium (IPC contract).
- **Disposition:** REFACTOR: a partial-patch command that merges under `write_lock`.
- **Required verification:** Rust merge tests; UI test with interleaved writes and a server-side change during a stale snapshot.
- **Effort:** M. **Priority:** P2. **Status:** **REMEDIATED** in `9486ec1` (PR #2, fix commit `4a0d73a`, merged 2027-01-02). New `patch_settings` command: `commit_settings` reads the settings under `write_lock` and `merge_settings_patch` applies only the sent fields, rejecting unknown keys, wrong types and `*ApiKey`. Every UI settings write now uses `api.patchSettings`. `update_settings` is kept but has no UI caller. Verified by 5 Rust merge tests and 3 UI tests; the 2 stale-snapshot tests failed before the fix. The overlapping-edit test already passed before, thanks to the optimistic update, and is kept as a guard. **Outstanding for VERIFIED CLOSED:** no test drives two real `patch_settings` calls concurrently through `AppState` (Phase 3).

### EXT-003 — Health thresholds still hardcoded in advisor / horizon / slidebar
- **Category:** 3 Scattered functionality.
- **Description:**
  - Partly fixed upstream: the tray ring (`tray_icon.rs:84-106`) and the Live cards (`LiveProvidersTab.tsx:415-426`, `:992`) now use the user's warn/crit settings.
  - Still hardcoded:
    - `TacticalAdvisor.tsx:208-215`: reserve ≥0.45, hot >0.5 %/h and <2.2 h.
    - `ResetHorizon.tsx:98,136`: urgent ≥10 %.
    - `ArsenalSlidebar.tsx:81,87`: warn = crit+12, fallback 50/20.
    - `App.tsx:1042,1063`: fleet pill `min<0.2` and `getHealthColor(min)` defaults.
    - `format.ts:163-164,180-181`: defaults 50/20, while the settings default is 20/10.
- **SYS / FEAT:** SYS-017, 018, 016 · FEAT-027, 028, 029.
- **Evidence class:** OBSERVED. **Counterevidence:** The advisor heuristics may be intentionally independent; there is no decision record.
- **Confidence:** High.
- **Consequence:** Colours and urgency disagree with the alert settings in some views.
- **Risk of modification:** Low–Medium (visual).
- **Disposition:** CONSOLIDATE, after a product decision on which heuristics should be independent.
- **Verification:** Snapshot tests of the colour bands.
- **Effort:** M. **Priority:** P3. **Status:** OPEN (narrowed).

### EXT-004 — Divergent "long reset window" rules
- **Category:** 4 Redundancy.
- **Description:** The backend `is_long_reset_window` (`monitor.rs:580-599`), the UI `ResetHorizon.tsx:95-96` (`weekly|monthly|7d` only), and the Live tab mute affordance `LiveProvidersTab.tsx:527` (`window !== "5h"`) each use a different rule.
- **SYS / FEAT:** SYS-004, 017 · FEAT-012, 028.
- **Evidence class:** OBSERVED. **Confidence:** High.
- **Consequence:** A window can be muteable but never reminded about, or shown as urgent but never alerted on.
- **Disposition:** CONSOLIDATE: carry the classification in the payload.
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-005 — Provider identity hardcoded across layers
- **Category:** 3 Scattered functionality.
- **Description:** The provider id, short name, icon, install hint and capabilities are repeated in many places:
  - `providers/mod.rs:57-63,99-105`.
  - `lib.rs:920` (`known = [antigravity, codex, claude]`) and `:2757` (static tooltip).
  - `monitor.rs:1226-1229,2214`.
  - 17 `ProviderSnapshot` literals across the providers.
  - `SettingsTab.tsx:130-134` (`PROVIDER_CATALOG`).
  - `LiveProvidersTab.tsx:104-139,274,822-829` (unknown providers get the Gemini icon).
  - `TacticalAdvisor.tsx:45-50`, `ResetHorizon.tsx:76-78` ("AGY").
  - `CommandPalette.tsx:306` (hints 1–3 only).
  - `App.tsx:125,499,574,622`.
- **SYS / FEAT:** SYS-006, 010, 016, 017, 019 · FEAT-006, 014, 021, 027.
- **Evidence class:** OBSERVED. **Confidence:** High.
- **Consequence:** Adding a provider takes about 15 edits. The API-balance providers were added without updating several sites, which is the root cause of EXT-038.
- **Disposition:** CONSOLIDATE: a provider metadata registry in the payload.
- **Effort:** M. **Priority:** P2. **Status:** OPEN (worse).

### EXT-006 — Hand-maintained TS ↔ Rust contract
- **Category:** 4 Redundancy.
- **Description:**
  - `models.rs` (495 LOC) is mirrored by hand in `types.ts` (243 LOC). Field names match at the baseline.
  - The settings defaults are copied three times: `App.tsx:103-134`, `demoData.ts:113-144`, `models.rs:344-379`. `menuBarDisplayMode` already drifts (TS `lowest_pct` vs Rust `icon_only` on Windows).
  - TS narrows enum strings that Rust types as `String`.
- **SYS / FEAT:** SYS-002, 016 · FEAT-036.
- **Evidence class:** OBSERVED. **Confidence:** High.
- **Disposition:** CONSOLIDATE (ts-rs/specta or a contract test).
- **Effort:** M. **Priority:** P2. **Status:** OPEN.

### EXT-007 — Tray-metric options the backend cannot resolve
- **Category:** 11 Operational liability.
- **Description:** The options are now built from live buckets (`SettingsTab.tsx:365-395`), so the old `3p-5h` option is gone. But `lowest_deepseek-api` and `lowest_openrouter-api` are offered, and `find_tray_metric` knows only the three CLI providers (`monitor.rs:1225-1234`). They fall back silently to `lowest_all`. The hardcoded fallback ids (`SettingsTab.tsx:385-393`) remain.
- **SYS / FEAT:** SYS-005, 019 · FEAT-014.
- **Evidence class:** OBSERVED. **Confidence:** High.
- **Disposition:** REFACTOR. **Effort:** S. **Priority:** P3. **Status:** OPEN (changed).

### EXT-008 — No logging; 158 discarded results; swallowed UI errors
- **Category:** 11 Operational liability.
- **Description:**
  - There is no log crate. The only output in the Rust code is one `eprintln!` in a test (`claude.rs:1198`).
  - 158 `let _ =` (84 in the draft): lib 61, monitor 36, storage 28, sound 11, claude 8, codex 7, manual_sync 6, linux_secrets 1.
  - Silent paths include:
    - tray toggle save failures (`lib.rs:2779,2818,2853`);
    - boot hotkey registration (`:3001`);
    - the silent hotkey revert on import (`:2139-2143`);
    - all history, reminder, check-in and snapshot saves (`monitor.rs:1861-1875`);
    - watcher failures (`:2326-2335`);
    - sound thread spawn and players.
  - Frontend: 11 `.catch(() => {})` in `App.tsx`; `hideWindow()` has no catch (`:1186`); the `ErrorBoundary` has no `componentDidCatch`; no `console.*`.
- **SYS / FEAT:** all · FEAT-015, 018, 025, 035.
- **Evidence class:** VERIFIED (grep counts). **Confidence:** High.
- **Consequence:** Field failures cannot be diagnosed.
- **Disposition:** COMPLETE INTEGRATION (a rotating file log, surfacing important failures).
- **Effort:** M. **Priority:** P2. **Status:** OPEN (worse).

### EXT-009 — README claims contradicted or unverified
- **Category:** 9 Documentation debt.
- **Description:**
  - Fixed since the draft: "Five Crafted Themes", smart polling 2×, 5.5 s undo, 30 s–10 m.
  - Still CONTRADICTED:
    - watcher "<200ms" vs a 250 ms debounce plus ≥1 s gap (`monitor.rs:2346-2355`);
    - "Zero Idle Wakeups" vs the periodic poll and the 60 s watcher re-check.
  - Inconsistent: badge "5 Skins + Cyber"; Mini HUD "440×196" vs 256 with more than 3 providers.
  - Test counts "66" / badge "82" match only a Linux run, while CI is macOS/Windows (64/65).
  - UNVERIFIED: "npm audit 0", "<50ms".
  - Linux is called "checked" but has no CI.
  - The project tree omits 8 files.
  - Privacy wording should state the outbound HTTPS calls (EXT-031).
- **SYS / FEAT:** SYS-021 · FEAT-017, 036.
- **Evidence class:** OBSERVED / CONTRADICTED. **Confidence:** High.
- **Disposition:** DOCUMENT. **Effort:** S. **Priority:** P3. **Status:** OPEN (changed).

### EXT-010 — Unused JS plugin packages; capabilities exceed use
- **Category:** 7 Dependency waste.
- **Description:** `@tauri-apps/plugin-autostart` and `@tauri-apps/plugin-notification` (`package.json:19-20`) are not imported anywhere; the webview imports only `@tauri-apps/api/core` and `event`. The capabilities grant `notification:default`, `autostart:default` and window hide/show/set-focus (`capabilities/default.json`), but the webview only uses the app's own commands. `start-dragging` is still needed.
- **SYS / FEAT:** SYS-021.
- **Evidence class:** VERIFIED (grep). **Confidence:** High.
- **Risk of removal:** Low for the npm packages; capability removal needs a manual check on each OS.
- **Disposition:** REMOVE CANDIDATE (re-run C2 first).
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-011 — Content-Security-Policy disabled
- **Category:** 11 Operational liability.
- **Description:** `"csp": null` (`tauri.conf.json:33`). The webview now handles API key entry and renders text from CLI and HTTP error bodies. React escapes text, so no injection sink was found, but there is no defence in depth.
- **SYS / FEAT:** SYS-021, 016 · FEAT-006, 033.
- **Evidence class:** OBSERVED. **Counterevidence:** The bundle is local; no `dangerouslySetInnerHTML` was found in scope (INFERRED from the reviewers).
- **Confidence:** Medium.
- **Disposition:** INVESTIGATE (define a strict CSP and test it on 3 OSes).
- **Effort:** S–M. **Priority:** P3. **Status:** OPEN.

### EXT-012 — Bucket ids as global keys; TSV heuristic
- **Category:** 5 Architectural drift.
- **Description:** The bucket id is the key for history (`storage.rs:518`), alert levels (`monitor.rs:1721`), reminders (`:803`), `muted_reset_cycles` (`:652`) and the tray metric (`:1232`), with no provider prefix. Antigravity ids are used verbatim. The TSV fallback classifies windows with `contains("5")` (`antigravity.rs:152-164`).
- **SYS / FEAT:** SYS-003, 007, 013 · FEAT-001, 026.
- **Evidence class:** OBSERVED; a collision is INFERRED. **Confidence:** Medium.
- **Risk of modification:** High (history migration).
- **Disposition:** REFACTOR (prefix ids, with a migration).
- **Effort:** M–L. **Priority:** P3. **Status:** OPEN.

### EXT-013 — History clone per delta; unchanged snapshot rewritten every 5 min
- **Category:** 10 Resource waste.
- **Description:** Mostly fixed upstream: history is now append-only JSONL with compaction every 60 samples and a 3000-per-bucket cap covering 7 days. Remaining:
  - The full history is cloned and burn rates are recomputed on every poll with a delta (`monitor.rs:1697-1699`).
  - `last_snapshot.json` is rewritten and fsynced every 300 s even when unchanged (`storage.rs:421`).
  - `last_cleared_history` holds a full copy until restart.
- **SYS / FEAT:** SYS-013 · FEAT-026.
- **Evidence class:** VERIFIED (code); the magnitude is UNKNOWN. **Confidence:** Medium.
- **Disposition:** MEASURE. **Effort:** S. **Priority:** P4. **Status:** OPEN (mostly fixed).

### EXT-014 — Clear-history vs poll race
- **Category:** 5 Architectural drift.
- **Description:** `clear_usage_history` takes `write_lock` (`lib.rs:2315`), but `finish_refresh` uses `commit_lock` (`monitor.rs:1698`). A poll that lands between the disk clear and the memory clear appends its delta to the emptied file. Now only delta lines are affected. Also, restore drops samples recorded since the clear (`lib.rs:2345-2348`).
- **SYS / FEAT:** SYS-003, 013 · FEAT-026.
- **Evidence class:** SUSPECTED (interleaving not reproduced). **Confidence:** Medium.
- **Disposition:** INVESTIGATE (deterministic interleaving test).
- **Effort:** S–M. **Priority:** P3. **Status:** OPEN (reduced).

### EXT-015 — Threshold-alert dedup not persisted
- **Category:** 3 Scattered functionality.
- **Status:** **VERIFIED CLOSED** before `429030f` (upstream, commit `ba4e2ef`).
- **Evidence:** `alert_levels.json` (`storage.rs:754-761`; `monitor.rs:198,252-270`). The test `sent_alert_levels_survive_a_restart` passed at the baseline.
- **Residual:** Vault low-balance alerts are evaluated only on edit or sync, tracked under FEAT-031.
- **SYS / FEAT:** SYS-004 · FEAT-010.
- **Confidence:** High.

### EXT-016 — Statusline bridge silently overwritten; loader not verified
- **Category:** 11 Operational liability (secondary: 12 stranded investment).
- **Description:**
  - Fixed since the draft: the toolkit is now detected for hint text, and the README names the dependency.
  - Remaining:
    - `upgrade_bridge_plugin_if_outdated` rewrites `ai_arsenal_bridge.py` on every startup whenever its content differs, discarding user edits and ignoring errors (`claude.rs:385-393`, `lib.rs:2590`).
    - "Installed" means only that the file exists (`:356-358`); the app never confirms the toolkit loads it.
    - Toolkit detection reads only `~/.claude/settings.json` (`:927-938`).
    - Unlinking leaves the telemetry JSON in place, and it keeps being read (`:1007-1016`).
    - The README gives no install link for the toolkit.
- **SYS / FEAT:** SYS-009 · FEAT-003.
- **Evidence class:** VERIFIED (overwrite), OBSERVED (rest). **Confidence:** High.
- **Disposition:** COMPLETE INTEGRATION ("no telemetry received since …" health state, and no overwrite of a user-modified file).
- **Effort:** M. **Priority:** P2. **Status:** OPEN (narrowed).

### EXT-017 — Codex child: sync-shutdown gap, hidden-but-alive, version literal
- **Category:** 11 Operational liability.
- **Description:**
  - `shutdown_codex_client_sync` uses `try_lock` (`codex.rs:174-182`). A `Drop` impl exists, but the static is never dropped.
  - Response routing by id ignores `method` (`:317-329`).
  - `clientInfo.version` is the literal "0.1.0" (`:362`).
  - The child stays alive while Codex is hidden (`monitor.rs:2153`; shutdown only on quit or timeout).
- **Counterevidence:** The normal quit paths await the async shutdown first (`lib.rs:2513,2923`).
- **SYS / FEAT:** SYS-008 · FEAT-002.
- **Evidence class:** OBSERVED. **Confidence:** Medium.
- **Disposition:** INVESTIGATE. **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-018 — Manual refresh waits behind a running full poll
- **Category:** 10 Resource waste.
- **Description:** Largely fixed: there are per-provider locks, and `poll_single_provider` skips `poll_lock`. `refresh_now` still waits for a running full poll (`monitor.rs:2130`), and the alerts of fast providers wait for the slowest.
- **SYS / FEAT:** SYS-003 · FEAT-008.
- **Evidence class:** OBSERVED. **Confidence:** Medium.
- **Disposition:** MEASURE. **Effort:** S. **Priority:** P4. **Status:** OPEN (largely fixed).

### EXT-019 — Demo-mode code and fixtures in the production bundle
- **Category:** 6 Experimental residue.
- **Description:** `demoData.ts` (471 LOC, up from 329) is statically imported by `api.ts`, with 39 `isBrowserDemoMode()` branches and no `import.meta.env` gating. The production build at the baseline contains demo fixture strings. It cannot activate inside Tauri.
- **SYS / FEAT:** SYS-020 · FEAT-039.
- **Evidence class:** VERIFIED (`npm run build` plus grep of `dist/assets`). **Confidence:** High.
- **Disposition:** ISOLATE (a build flag or a separate entry point). **Effort:** S. **Priority:** P4. **Status:** OPEN (grown).

### EXT-020 — Dead-code and residue candidates
- **Category:** 1 Dead code.
- **Description:**
  - **Unused TS exports:** `useWallClockMs` (`ClockText.tsx:105`); `EVENT_STATE_UPDATED` / `EVENT_VISIBILITY_CHANGED` (used only inside `api.ts`); `PaletteCommand`; `QuickLog`.
  - **Stale Rust allowances:**
    - stale `#[allow(dead_code)]` on `UsageProvider::id` (`providers/mod.rs:48`);
    - the `CACHED_CLI_BINS` key tuple whose second element is always `None` (`:22`);
    - test-only shims `collect_expiring_quotas` / `evaluate_reset_reminders` compiled into production (`monitor.rs:770,841`);
    - the dead comparison `api_keys_changed` (`lib.rs:1188-1189`);
    - an unreachable mini-mode branch (`App.tsx:551-553`).
  - **Orphan CSS selectors:** `.cli-diag-list`, `.danger-actions`, `.inline-check-row`, `.manual-action-inline`, `.pool-summary-strip`.
  - **Classes with no CSS rule:** `filter-clear-btn`, `api-key-box`, `sb-float-val`, `is-focused`.
  - **Assets:** `docs/assets/hero-banner.svg` is unreferenced.
  - **Build config:** mobile crate types `staticlib`/`cdylib` and `mobile_entry_point` in a desktop-only app.
  - **Lints:** 5 clippy lints.
  - The old orphans `.backup-actions-grid`, `.filter-active-bar` and `.toast-banner` have been removed.
- **SYS / FEAT:** SYS-016, 019, 021 · FEAT-041.
- **Evidence class:** VERIFIED (grep) / OBSERVED (CSS scan is heuristic). **Confidence:** High.
- **Disposition:** REMOVE CANDIDATE (C2 protocol). **Effort:** S. **Priority:** P3. **Status:** OPEN (changed).

### EXT-021 — Dormant legacy data-dir migration with a stale file list
- **Category:** 1 Dead code.
- **Description:** `migrate_legacy_dir_if_needed` copies from `com.aiarsenal.app` (`storage.rs:89-111`). The identifier has been `com.aiarsenal.monitor` since the initial commit, so the migration likely never triggers. Its file list omits `history.jsonl`, `alert_levels.json`, `stale_checkins.json`, `balance_peaks.json` and `last_snapshot.json`.
- **SYS / FEAT:** SYS-013 · FEAT-042.
- **Evidence class:** OBSERVED; dormancy INFERRED. **Confidence:** Medium.
- **Disposition:** RETAIN (and document the intent). **Effort:** S. **Priority:** P4. **Status:** OPEN.

### EXT-022 — No UI, IPC-command or async-path tests
- **Category:** 8 Verification debt.
- **Description:**
  - The frontend has only `format.test.ts` and `quickLog.test.ts`. There is no jsdom and no vitest config, and 0 of the ~9 k TSX lines are tested.
  - Rust: none of the 37 commands is tested, nor `apply_backup`/undo, the tray handlers, `finish_refresh`, `poll_once_inner`, watcher debounce, `sync_manual_service_by_id`, `update_tray_appearance`, `is_in_quiet_hours`, the JSONL append path, the platform FFI, or the macOS Keychain.
  - Live tests are `#[ignore]` and never run.
- **SYS / FEAT:** all · every STATICALLY INSPECTED feature (see [FEATURES B4](FEATURES.md#b4-traceability-feature--persistence--tests--untested)).
- **Evidence class:** VERIFIED (inventory). **Confidence:** High.
- **Disposition:** COMPLETE INTEGRATION. **Effort:** L (incremental). **Priority:** P2. **Status:** OPEN.

### EXT-023 — Duplicated forecasting and tolerance constants
- **Category:** 4 Redundancy.
- **Description:**
  - Burn threshold 0.15 %/h appears in `storage.rs:952`, `Sparkline.tsx:46`, and `LiveProvidersTab.tsx:464,620,743`.
  - "Depletes before reset" is computed twice with different inputs (`LiveProvidersTab.tsx:463-468` vs `Sparkline.tsx:69-72`).
  - Token formatting is duplicated (`claude.rs:439` vs `LiveProvidersTab.tsx:190`).
  - The mute tolerance of 1800 s appears in `format.ts:310` and `monitor.rs:43`.
- **SYS / FEAT:** SYS-013, 017 · FEAT-013, 026.
- **Evidence class:** OBSERVED. **Confidence:** High.
- **Disposition:** CONSOLIDATE. **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-024 — Low-cohesion `lib.rs`/`monitor.rs`; duplicated blocks already diverged
- **Category:** 5 Architectural drift.
- **Description:**
  - `lib.rs` grew from 1441 to 3253 LOC (host, 37 commands, sanitizers, backup, ~450 LOC of FFI with 6 `unsafe` blocks). `monitor.rs` is 3326 LOC (polling, alerts, tray, Vault domain, key lifecycle, window state).
  - Duplication has already **diverged behaviour**:
    - `update_settings` clears `provider_failures` when a path changes (`lib.rs:1228`), but `apply_backup` does not (`:2267-2276`);
    - the change-detection code is copied (`:1181-1198` vs `:2182-2202`);
    - the three tray toggles are near-identical (`:2768-2881`);
    - quit is duplicated (`:2511-2515` / `:2919-2926`).
  - Analytics live in `storage.rs:888-1018`.
- **SYS / FEAT:** SYS-001, 002, 003, 011, 013 · FEAT-015, 026.
- **Evidence class:** VERIFIED. **Confidence:** High.
- **Consequence:** Every cross-cutting change must touch several copies. The divergence above is a real bug class.
- **Risk of modification:** Medium–High (large move; needs EXT-022 tests first).
- **Disposition:** REFACTOR. **Effort:** L. **Priority:** P2. **Status:** OPEN (worse).

### EXT-025 — Platform asymmetry
- **Category:** 11 Operational liability.
- **Description:**
  - Improved since the draft: Windows has more search dirs, and Linux is now deliberately supported (DMABUF workaround, zenity/kdialog, `gsettings`, Secret Service, GNOME menu order).
  - Remaining asymmetries:
    - Windows children get no PATH augmentation (`providers/mod.rs:308-313`);
    - GNOME gives no tray rect (`lib.rs:457`);
    - the Windows system sound ignores volume;
    - the Claude cache lives in `~/.cache` on macOS;
    - there is no Linux CI (EXT-039).
- **SYS / FEAT:** SYS-001, 006, 015 · FEAT-007, 016.
- **Evidence class:** OBSERVED. **Confidence:** Medium.
- **Disposition:** DOCUMENT (platform matrix). **Effort:** S. **Priority:** P3. **Status:** OPEN (changed).

### EXT-026 — Vault upsert of an unknown id returns Ok; no delete confirmation
- **Category:** 11 Operational liability.
- **Description:** Delete now has undo (`restore_manual_service`, a 5.5 s toast, and a 60 s key grace). Remaining:
  - An upsert with an unknown id returns Ok without saving (`lib.rs:1410-1412,1461`), unlike `renew_manual_service`, which errors (`:1584-1586`).
  - There is no confirmation before delete.
- **SYS / FEAT:** SYS-011 · FEAT-029.
- **Evidence class:** VERIFIED. **Confidence:** High.
- **Disposition:** REFACTOR. **Effort:** S. **Priority:** P3. **Status:** OPEN (narrowed).

### EXT-027 — Stale Claude readings still drive alerts, reminders and the tray
- **Category:** 11 Operational liability.
- **Description:** The label is fixed: "LIVE QUOTA" appears only under 15 min, otherwise "SEEN n AGO" (`claude.rs:881-925`, tested). Behaviour is unchanged: the snapshot status stays `ok`, so `finish_refresh` and `collect_all_expiring_quotas` act on a days-old reading (`monitor.rs:667-705,1711-1764`). A reminder can say "80 % unused" based on stale data.
- **SYS / FEAT:** SYS-004, 009 · FEAT-003, 005, 009, 010.
- **Evidence class:** INFERRED. **Confidence:** Medium.
- **Disposition:** REFACTOR (a freshness cutoff for alerts and the tray). **Effort:** S. **Priority:** P3. **Status:** OPEN (narrowed).

### EXT-028 — No release, signing or update pipeline; floating toolchain
- **Category:** 11 Operational liability (secondary: 12).
- **Description:** 0 git tags. CI builds with `--no-bundle` and uploads no artifacts. It uses `dtolnay/rust-toolchain@stable`, and there is no `rust-toolchain` file. No updater plugin. The version `0.1.0` is duplicated in `Cargo.toml`, `tauri.conf.json`, `package.json`, `SettingsTab.tsx:1680` and `codex.rs:362`.
- **SYS / FEAT:** SYS-021.
- **Evidence class:** VERIFIED. **Confidence:** High.
- **Disposition:** INVESTIGATE (needs a product decision on distribution). **Effort:** M. **Priority:** P4. **Status:** OPEN.

### EXT-029 — Comment and label drift
- **Category:** 9 Documentation debt.
- **Description:**
  - The `storage.rs:17-19` comment gives both "~3.5–7d" and "a full week".
  - Comments say "24h" where Vault leads go to 72 h (`monitor.rs:577-578,656-657`; `tray_icon.rs:83`).
  - The tray label "Reset Reminders (24h / 12h / Hourly)" (`lib.rs:2676`) is incomplete.
  - "WITHOUT writing disk" (`monitor.rs:2170`) is contradicted by the mid-poll peak save.
  - "zero idle wakeups" (`:2277`) is contradicted by the 60 s watcher re-check.
  - The `lib.rs:2015` comment on backup keys is contradicted (EXT-033).
  - Fixed since the draft: the Sparkline "8h" comment.
- **SYS / FEAT:** SYS-003, 005, 013 · FEAT-012.
- **Evidence class:** OBSERVED. **Confidence:** High.
- **Disposition:** DOCUMENT. **Effort:** S. **Priority:** P4. **Status:** OPEN (changed).

### EXT-030 — Vault editor closes and discards input after a failed save
- **Category:** 11 Operational liability (same class as EXT-001).
- **Description:**
  - `ManualServicesTab.handleSave` (`:915-941`) awaits `onUpsert`, which is `void` (`App.tsx:775-780`). It then optionally awaits `onSetApiKey`, and **always** closes the drawer. A failed save therefore discards the typed input.
  - When a key is also saved, its success toast (`App.tsx:895-900`) **replaces the upsert error**.
  - `handleSaveApiKeyOnly` (`:943-965`) stores the key even if the preceding upsert failed, and clears the draft regardless. The Settings API key drafts are also cleared on failure (`SettingsTab.tsx:1371,1419`).
- **SYS / FEAT:** SYS-018, 019, 016 · FEAT-029, 032, 036.
- **Evidence class:** OBSERVED (re-read by the author). **Confidence:** High.
- **Consequence:** Lost input, and a false impression that the card was saved.
- **Disposition:** REFACTOR (keep the drawer and drafts on failure; gate the key save on a successful upsert).
- **Verification:** Component test with a rejecting `upsert_manual_service`.
- **Effort:** S. **Priority:** P2. **Status:** **VERIFIED CLOSED** in `9486ec1` (PR #2, fix commit `4a0d73a`, merged 2027-01-02). Passing tests: the three EXT-030 cases in `src/App.feedback.test.tsx`; CI passed on macOS and Windows. `handleSave` closes the drawer only after a successful upsert, and a successful key store if one was entered. `handleSaveApiKeyOnly` stops if the provider upsert fails. Key drafts are cleared only on success. Verified by 3 tests (2 failed before the fix).

### EXT-031 — Balance endpoints called every poll with no backoff
- **Category:** 11 Operational liability.
- **Description:**
  - When a key exists, `fetch_optional_api_balances` calls `https://api.deepseek.com/user/balance` and/or `https://openrouter.ai/api/v1/credits` on **every** poll (default 60 s): `balances.rs:149,320`, `monitor.rs:2166-2168`.
  - Balances bypass the hidden-provider and failure-backoff logic applied to CLI providers, and there is no retry policy.
  - Linked Vault cards call the same endpoints again per card (`monitor.rs:2257`; EXT-036), so the same key can be used twice per poll (INFERRED).
  - The draft audit (at `9abca88`) stated the app makes no network calls; that is **CONTRADICTED**.
- **SYS / FEAT:** SYS-010, 011 · FEAT-006, 032.
- **Evidence class:** VERIFIED (code). **Counterevidence:** Opt-in (needs a key), HTTPS, read-only endpoints.
- **Confidence:** High.
- **Consequence:** Unnecessary traffic, possible vendor rate limiting, and error storms on bad keys or outages. Also a privacy-disclosure gap.
- **Disposition:** REFACTOR (a shared client with backoff and a cadence independent of the CLI poll).
- **Effort:** M. **Priority:** P2. **Status:** OPEN.

### EXT-032 — Two divergent clients for the same balance APIs
- **Category:** 4 Redundancy.
- **Description:** `balances.rs:143-450` uses typed structs; `manual_sync.rs:437-528` uses `serde_json::Value`, a different `Accept` header, and error-body snippets. Behaviour differs:
  - a missing OpenRouter `total_credits` is success with 0 on the live card, but an error in Vault sync;
  - an unparsable DeepSeek balance becomes 0 and "Depleted" on the live card, but an error in sync.
- **SYS / FEAT:** SYS-010, 011 · FEAT-006, 032.
- **Evidence class:** OBSERVED. **Confidence:** High.
- **Disposition:** CONSOLIDATE. **Effort:** M. **Priority:** P2. **Status:** OPEN.

### EXT-033 — Backup import accepts plaintext API keys; preview hides them
- **Category:** 11 Operational liability (secret handling).
- **Description:**
  - `clean_settings` does not touch `deepseek_api_key` / `openrouter_api_key`.
  - `apply_backup` keeps incoming non-`None` values (`lib.rs:2123-2129`) and writes them to `settings.json` in plaintext. The balance fetch then uses them as a fallback (`balances.rs:92-112`).
  - `diff_backup` removes `*ApiKey` fields from the preview, citing "Backups never contain keys, and importing keeps the current ones" (`lib.rs:2015-2016`). That comment is contradicted by `:2124-2129` (re-read by the author).
- **SYS / FEAT:** SYS-014, 012 · FEAT-034, 043.
- **Evidence class:** VERIFIED (code). **Counterevidence:** Exports always carry `null`, so this needs a hand-edited or foreign file. The key is migrated to the OS store on the next start (`monitor.rs:156-184`).
- **Confidence:** High.
- **Consequence:** A secret is silently written to disk in plaintext, and replaces a stored key, without appearing in the preview.
- **Disposition:** REFACTOR (force `None` in `sanitize_backup_payload`).
- **Verification:** A sanitizer test.
- **Effort:** S. **Priority:** P2. **Status:** OPEN. Fix pending merge: commit `1b42733` on branch `phase-2-secret-backup-integrity`, not yet merged to `main`. `sanitize_backup_payload` clears both keys, and `apply_backup` always keeps the current keys, for imports and undos alike, so the preview comment is now true. Verified by `backup_import_never_carries_api_keys` (failed before the fix with `Some("sk-from-a-file")`).

### EXT-034 — Import undo consumed on refusal; late undo loses keys; checks race
- **Category:** 11 Operational liability.
- **Description:**
  - `undo_backup_import` calls `take()` before the "Vault changed" check and before `apply_backup` (`lib.rs:2067-2085`). A refusal or a failed save therefore destroys the undo record.
  - The import snapshot and the undo check both run outside `write_lock` (`:2045-2048`, `:2065-2084`). The check compares only the Vault, so settings changed after the import are silently reverted.
  - Keys for cards dropped by the import are purged after 60 s (`:2284`; `monitor.rs:2019`). `import_undo` has no time limit, so a later undo restores the cards with `has_api_key=false` (INFERRED).
- **SYS / FEAT:** SYS-014 · FEAT-034.
- **Evidence class:** VERIFIED (ordering) / INFERRED (key loss). **Confidence:** Medium.
- **Disposition:** REFACTOR. **Effort:** S–M. **Priority:** P3. **Status:** OPEN. Fix pending merge: commit `1b42733` on branch `phase-2-secret-backup-integrity`, not yet merged to `main`.
  - `import_backup_json` and `undo_backup_import` hold `write_lock` across the snapshot, the apply and the record; `apply_backup` now expects the caller to hold it.
  - The undo checks the record in place (`check_import_undo`) and clears it only after the undo succeeds.
  - The record now keeps the imported settings too, and an undo is refused if settings changed after the import, not only the Vault.
  - Keys of cards the undo can restore stay in the pending-delete list past the 60 s grace period; they are deleted at the next purge after the undo is gone, or at the next start.
  - Verified by `import_undo_refuses_to_discard_later_vault_or_settings_edits` and `keys_an_import_undo_can_restore_outlive_the_grace_period`. Both use new functions, so they could not run against the old code. The ordering and locking in the two commands are STATICALLY INSPECTED only: there is no Tauri command test harness (EXT-022).

### EXT-035 — Repair paths overwrite `.bak` with the malformed primary
- **Category:** 11 Operational liability.
- **Description:** `load_settings` handles a partly unreadable file by copying it to `*.corrupt.<ts>` and then calling `save_settings`, which has `keep_backup=true` (`storage.rs:280-283`, `:296-298`). `write_json_atomic` then copies the **bad primary over `settings.json.bak`** (`:194-208`). The field merge never consults `.bak`, so invalid fields fall back to defaults even when `.bak` holds good values. The Vault repair has the same pattern (`:341,347`). This contradicts the intent stated at `:235-236`.
- **SYS / FEAT:** SYS-013 · FEAT-037.
- **Evidence class:** VERIFIED (re-read by the author). **Counterevidence:** Readable fields are kept, and the corrupt copy is preserved.
- **Confidence:** High.
- **Disposition:** REFACTOR (recover bad fields from `.bak`; do not rotate `.bak` on a repair save).
- **Verification:** A storage test with a good `.bak` and a partly bad primary.
- **Effort:** S. **Priority:** P3. **Status:** OPEN. Fix pending merge: commit `1b42733` on branch `phase-2-secret-backup-integrity`, not yet merged to `main`. Repair saves use `save_repaired`, which does not rotate `.bak`. `merge_readable_settings` takes an unreadable field from `.bak` when it is valid there, and the notice lists restored and reset fields separately. Verified by `settings_repair_keeps_the_good_backup_and_restores_bad_fields_from_it` and `vault_repair_does_not_overwrite_the_backup`. Both failed before the fix: the poll interval reset to 60 instead of the backup's 120, and the damaged Vault file replaced `.bak`.

### EXT-036 — Linked Vault sync rewrites `manual_services.json` + `.bak` every poll
- **Category:** 10 Resource waste.
- **Description:** After every full poll, each card with an API provider and key runs `sync_manual_service_by_id` (`monitor.rs:2094-2117,2257`). Success updates `last_synced_at`; failure sets `last_sync_error`. Either way it calls `save_manual_services_async` (`:1963-1966`, re-read by the author): pretty JSON, a `.bak` copy and 2 fsyncs. The backup of user-authored data is therefore never older than one poll interval, which weakens EXT-035-style recovery.
- **SYS / FEAT:** SYS-011, 013 · FEAT-032.
- **Evidence class:** VERIFIED (code); the byte volume is UNKNOWN. **Confidence:** High.
- **Disposition:** REFACTOR (write only on a material change; keep sync metadata separate).
- **Effort:** S–M. **Priority:** P3. **Status:** OPEN.

### EXT-037 — Notification delivery failures are unobservable
- **Category:** 11 Operational liability.
- **Description:** `dispatch_notification` maps errors to a macOS "check System Settings" hint (`monitor.rs:1067-1079`). But `tauri-plugin-notification` 2.8.1 `show()` spawns delivery and discards the result (`desktop.rs:435-441`, `let _ = notification.show();`, read in the local cargo registry). Permission denial therefore returns `Ok`, the hint never appears, and "Test Alert" reports success even after EXT-001 is fixed.
- **SYS / FEAT:** SYS-004 · FEAT-010, 011, 012, 035.
- **Evidence class:** OBSERVED (dependency source). **Counterevidence:** The behaviour may differ on mobile or on other plugin paths (UNKNOWN).
- **Confidence:** Medium.
- **Disposition:** INVESTIGATE (permission-state query API; surface the status in Settings).
- **Effort:** M. **Priority:** P3. **Status:** OPEN.

### EXT-038 — Hide/Retry/Refresh on API-balance cards do nothing but report success
- **Category:** 2 Orphaned functionality.
- **Description:**
  - The error-card Hide, Retry and Refresh buttons render for every provider (`LiveProvidersTab.tsx:1191-1197,1237-1253`), including `deepseek-api` and `openrouter-api`.
  - **Hide:** `handleHideProvider` sends `hiddenProviders:[…, "deepseek-api"]`, which `clean_settings` drops because it keeps only the 3 known ids (`lib.rs:920,934-938`). The UI still says "Provider hidden (re-enable in Settings)", and Settings cannot list these providers (`SettingsTab.tsx:130-134`).
  - **Retry/Refresh:** `poll_single_provider` finds no live provider for these ids (`monitor.rs:2266-2271`), yet still runs `finish_refresh`.
  - **"Copy CLI cmd"** copies the literal id.
- **SYS / FEAT:** SYS-017, 002, 003 · FEAT-006.
- **Evidence class:** OBSERVED (re-read by the author). **Confidence:** High.
- **Consequence:** The user cannot dismiss an erroring balance card and is told they did.
- **Disposition:** REFACTOR (capability flags per provider, EXT-005).
- **Effort:** S. **Priority:** P2. **Status:** OPEN.

### EXT-039 — No Linux CI; no lint gates
- **Category:** 8 Verification debt.
- **Description:**
  - The CI matrix is `[windows-latest, macos-latest]` (`ci.yml:14`). Two recent commits target Linux, yet Linux-only code is never compiled in CI:
    - `linux_secrets.rs`;
    - `lib.rs:707-757,2519-2536`;
    - 2 Linux-only tests.
  - There are no `cargo clippy`, `cargo fmt --check` or eslint gates. `tsc` is the only static gate.
- **SYS / FEAT:** SYS-021 · FEAT-033, 040.
- **Evidence class:** VERIFIED. **Confidence:** High.
- **Disposition:** COMPLETE INTEGRATION (an ubuntu job with webkit2gtk; clippy with `-D warnings` after fixing the 5 lints).
- **Effort:** S–M. **Priority:** P2. **Status:** OPEN.

### EXT-040 — Windows `.cmd` shims may orphan grandchild processes
- **Category:** 11 Operational liability.
- **Description:** npm-installed `agy.cmd` and `codex.cmd` run through `cmd.exe /D /C` (`providers/mod.rs:164-171`; candidates `codex.rs:205`, `antigravity.rs:74`). `kill()` terminates only `cmd.exe` (`codex.rs:136-155`), and no job object is used. On timeout, reconnect or quit, the real node/codex process may stay alive.
- **SYS / FEAT:** SYS-006, 008 · FEAT-002.
- **Evidence class:** INFERRED. **Counterevidence:** The app-server may exit when stdin closes (UNKNOWN).
- **Confidence:** Medium.
- **Disposition:** INVESTIGATE (reproduce on Windows; use a job object). **Effort:** M. **Priority:** P3. **Status:** OPEN.

### EXT-041 — Blocking key-store and diagnostics work on the main thread at startup
- **Category:** 10 Resource waste.
- **Description:** `AppState::new` runs in `setup` on the main thread (`lib.rs:2591`), before the tray exists. It does:
  - `has_api_key` ×2: up to 2×4 s over D-Bus on Linux, or `security` spawns with no timeout on macOS;
  - plaintext-key migration: a store that can wait up to 120 s on Linux;
  - CLI diagnostics;
  - loading 9 state files;
  - the bridge upgrade (`:2590`).
- **SYS / FEAT:** SYS-001, 003, 012 · FEAT-033, 043.
- **Evidence class:** INFERRED (not measured). **Confidence:** Medium.
- **Disposition:** MEASURE. **Effort:** S–M. **Priority:** P3. **Status:** OPEN.

### EXT-042 — Linux keyring: abandoned threads, uncached misses, cards silently hidden
- **Category:** 11 Operational liability.
- **Description:**
  - A `recv_timeout` leaves the spawned thread running (`linux_secrets.rs:33-40`).
  - `Unavailable` results are not cached (`manual_sync.rs:283`), so with an unresponsive keyring each poll can spawn more hanging threads (SUSPECTED).
  - A locked keyring makes `load_api_key` return `None`, so there is no fetch and the card is removed (`balances.rs:114-128`, `monitor.rs:2213-2216`). The README says the balances "wait". Vault cards, by contrast, show a locked message.
- **SYS / FEAT:** SYS-012, 010 · FEAT-006, 033.
- **Evidence class:** OBSERVED / SUSPECTED. **Confidence:** Medium.
- **Disposition:** REFACTOR. **Effort:** S–M. **Priority:** P3. **Status:** OPEN.

### EXT-043 — Key stored for a non-existent card; key deleted before the Vault save
- **Category:** 11 Operational liability.
- **Description:**
  - `set_manual_api_key` stores the key (`lib.rs:1849`) before looking up the card (`:1860`). There is no else branch and no purge enqueue, so a concurrent delete leaves a key in the OS store permanently.
  - `upsert_manual_service` deletes the card's key (`:1457-1459`, result discarded) before `save_manual_services_async` (`:1462`). If the save fails, memory and disk still say `has_api_key=true`, but the key is gone.
- **SYS / FEAT:** SYS-002, 011, 012 · FEAT-029, 032, 033.
- **Evidence class:** VERIFIED (ordering). **Confidence:** High.
- **Disposition:** REFACTOR (look up first; delete after a successful save). **Effort:** S. **Priority:** P3. **Status:** OPEN. Fix pending merge: commit `1b42733` on branch `phase-2-secret-backup-integrity`, not yet merged to `main`. `set_manual_api_key` finds the card under `write_lock` before storing ("This card no longer exists." otherwise) and removes a newly stored key if the Vault save fails and the card had no key before. `upsert_manual_service` deletes a key only after the Vault save succeeds. STATICALLY INSPECTED only: there is no Tauri command test harness (EXT-022), and a test would touch the real key store (EXT-048). **Remaining:** if the card already had a key, a failed save still leaves the new key in place of the old one.

### EXT-044 — Input validation gaps and divergent card sanitizers
- **Category:** 3 Scattered functionality.
- **Description:**
  - `clean_settings` (`lib.rs:884-961`) does not validate `tray_metric`, `snooze_until`, `muted_reset_cycles`, or the shortcut format. `update_settings` can therefore set a `snooze_until` of any length, bypassing the 24 h cap in `snooze_alerts` (`:1261`).
  - `restore_manual_service` (`:1743-1766`) bypasses every sanitizer and trusts `has_api_key` from the client.
  - `sanitize_backup_payload` never range-checks `reset_anchor_day`, which upsert limits to 1..=31 (`:1350`), and does not unify `next_reset_at` with `reset_at` (`:1336-1339`).
- **SYS / FEAT:** SYS-002, 014 · FEAT-013, 029, 034.
- **Evidence class:** VERIFIED. **Counterevidence:** The inputs come from the app's own UI.
- **Confidence:** High.
- **Disposition:** CONSOLIDATE (one card sanitizer; validate every settings field). **Effort:** S–M. **Priority:** P3. **Status:** OPEN.

### EXT-045 — Five definitions of "expiring"; redundant `reset_at`/`next_reset_at`
- **Category:** 3 Scattered functionality.
- **Description:** The five definitions:
  1. Card badge: `resetAt ?? nextResetAt`, lead ≥24 h, requires `remindBeforeReset` (`ManualServicesTab.tsx:484-496`).
  2. Summary pill: `resetAt` only, 7 d, remaining >1 % (`:1158-1164`).
  3. Filter: `resetAt` only, includes already-expired cards (`:1183-1187`).
  4. Horizon: ≥10 % (`ResetHorizon.tsx:132-136`).
  5. Backend: `reset_at.or(next_reset_at)`, lead 24/48/72, the user's min % (`monitor.rs:708-738`).

  `reset_at` and `next_reset_at` are always written equal (`monitor.rs:532-533,565-566`; `lib.rs:1337-1339`) but read in opposite order (`monitor.rs:544` vs `:518,712`).
- **SYS / FEAT:** SYS-011, 017, 018 · FEAT-028, 030, 031.
- **Evidence class:** OBSERVED; user impact INFERRED. **Confidence:** High.
- **Disposition:** CONSOLIDATE. **Effort:** M. **Priority:** P3. **Status:** OPEN.

### EXT-046 — Single-provider refreshes advance `last_poll_at`
- **Category:** 5 Architectural drift.
- **Description:** `finish_refresh` sets `last_poll_at` for the Claude fast path and for card refreshes too (`monitor.rs:1683`). `sync_on_flyout_open` uses it to decide whether to run a catch-up poll (`:2392-2399`). So a Claude prompt hides that the Antigravity and Codex readings are stale, the header "Synced" time misleads, and the persisted cache inherits it.
- **SYS / FEAT:** SYS-003 · FEAT-008.
- **Evidence class:** VERIFIED. **Counterevidence:** The poller's own deadline still fires.
- **Confidence:** High.
- **Disposition:** REFACTOR (track per-provider or full-poll timestamps). **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-047 — macOS transparency config contradicts itself; Mini HUD below `minHeight`
- **Category:** 5 Architectural drift.
- **Description:**
  - The config sets `transparent: true` (`tauri.conf.json:25`, `tauri.macos.conf.json:17`) with `macOSPrivateApi: false`, and Cargo has no `macos-private-api` feature. Tauri documents macOS window transparency as requiring the private API, so HudWindow vibrancy may be hidden behind an opaque webview (INFERRED).
  - `tauri.macos.conf.json` duplicates the base window block.
  - `set_mini_mode` sets 172–310 px (`lib.rs:2427`), but `minHeight` is 480 (`tauri.conf.json:21`). Whether the OS enforces that on a programmatic resize is platform-dependent.
- **SYS / FEAT:** SYS-001, 021 · FEAT-017, 020.
- **Evidence class:** SUSPECTED. **Counterevidence:** Commit `dc703a9` claims a Mini HUD fix; the glass look may be CSS-only.
- **Confidence:** Low.
- **Disposition:** INVESTIGATE (manual check on each OS). **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-048 — Rust tests touch the real key store and home directory
- **Category:** 8 Verification debt.
- **Description:** `sent_alert_levels_survive_a_restart` and `scheduled_reset_waits_for_a_vault_edit_and_keeps_both` construct `AppState::new`. That calls `has_api_key` against the real Keychain/D-Bus, `collect_cli_diagnostics`, and `is_bridge_installed` (`monitor.rs:186-204`). `bridge_keeps_known_limits…` runs the real Python and silently passes when Python is missing (`claude.rs:1197-1200`).
- **SYS / FEAT:** SYS-003, 009 · FEAT-003, 010.
- **Evidence class:** VERIFIED. **Confidence:** High.
- **Consequence:** Non-hermetic tests can prompt the keyring or behave differently in CI.
- **Disposition:** REFACTOR (inject the key store and home directory). **Effort:** M. **Priority:** P3. **Status:** OPEN.

### EXT-049 — Linux install script hazards
- **Category:** 11 Operational liability.
- **Description:**
  - `pkill -x ai-arsenal` kills any user process with that name (`scripts/install-linux.sh:16`).
  - A 256 px icon is written to `hicolor/256x256@2` (`:57`), which is probably the wrong directory.
  - It runs `npm ci` and `tauri build` from the network.
  - Uninstall leaves the JSONL cache, keyring items and bridge file behind.
  - No tests.
- **SYS / FEAT:** SYS-020 · FEAT-040.
- **Evidence class:** OBSERVED. **Confidence:** Medium.
- **Disposition:** REFACTOR. **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-050 — Claude scan: possible missed appends, `CLAUDE_CONFIG_DIR` ignored, cache location
- **Category:** 11 Operational liability.
- **Description:**
  - The directory-mtime fast path may skip appends to files that were not already known to be recent (`claude.rs:463-502`; SUSPECTED).
  - Deduplication is per file, so copied histories could double-count (UNKNOWN).
  - `claude_home()` is hardcoded to `~/.claude` (`:344-346`).
  - The cache lives in `~/.cache/ai-arsenal` on macOS and ignores `XDG_CACHE_HOME` (`:207-224`).
  - There is no timeout on the blocking scan (`:1003`).
- **SYS / FEAT:** SYS-009 · FEAT-004.
- **Evidence class:** SUSPECTED / OBSERVED. **Confidence:** Low.
- **Disposition:** INVESTIGATE. **Effort:** M. **Priority:** P3. **Status:** OPEN.

### EXT-051 — Codex window labelling and strict integer contract
- **Category:** 8 Verification debt.
- **Description:** A 240–360 min window is labelled "5h" (`codex.rs:434-447`). `used_percent: i32` is required (`:58`), so a float or `null` fails the whole payload. There are no tests for the RPC framing, reconnect, or `window_meta` edge cases.
- **SYS / FEAT:** SYS-008 · FEAT-002.
- **Evidence class:** OBSERVED. **Confidence:** Medium.
- **Disposition:** INVESTIGATE (tolerant parsing plus fixtures). **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-052 — Windows key save can delete the previous key
- **Category:** 11 Operational liability.
- **Description:** On a failed rename, `remove_file(path)` runs before the retry (`manual_sync.rs:245-254`). A second failure leaves no key at all.
- **SYS / FEAT:** SYS-012 · FEAT-033.
- **Evidence class:** OBSERVED. **Confidence:** Medium.
- **Disposition:** REFACTOR (use `ReplaceFileW` or keep the old file until success). **Effort:** S. **Priority:** P4. **Status:** OPEN. Fix pending merge: commit `1b42733` on branch `phase-2-secret-backup-integrity`, not yet merged to `main`. The new `replace_key_file` retries the rename 4 times with short waits and never removes the old file, so a failed save keeps the previous key. Verified by `failed_key_file_replace_keeps_the_old_key` on macOS. The Windows build of the change is compiled only by CI, and the locked-file case has not been reproduced on Windows.

### EXT-053 — Keychain items created via `/usr/bin/security`: ACL exposure unanalysed
- **Category:** 11 Operational liability (security).
- **Description:** Items are created by the `security` tool (`manual_sync.rs:199-235`), so that tool is likely in the item's trusted-application list. Any same-user process might then read the key with `security find-generic-password -w` without a prompt. DPAPI CurrentUser without entropy is comparable on Windows.
- **SYS / FEAT:** SYS-012 · FEAT-033.
- **Evidence class:** INFERRED (raised from SUSPECTED by the Phase 2 investigation below; the ACL itself was not dumped). **Confidence:** Medium (was Low).
- **Disposition:** INVESTIGATE (inspect the item ACL; consider the Security framework API). **Effort:** M. **Priority:** P3. **Status:** INVESTIGATING (2027-01-02).
- **Investigation (Phase 2):**
  - OBSERVED: the key is written with `security -i` and passed on stdin, so it never appears in a process list (`manual_sync.rs`, `store_api_key`). `add-generic-password` is called without `-T`, and the app reads keys back with `/usr/bin/security find-generic-password -w` (`load_api_key_uncached`).
  - INFERRED (Medium): by the documented default, an item created without `-T` trusts the creating program, here `/usr/bin/security`. The app's own silent reads rely on that. Any process running as the same user can therefore read the key with the same command, without a prompt.
  - Not verified: the item ACL was not dumped, because that would mean writing a test item into the user's real login keychain.
  - **Options:** (a) accept and document it, since same-user malware is mostly out of scope for a desktop tray app; (b) use the Security framework directly, so the signed app is the only trusted reader. Option (b) needs a new dependency (such as `security-framework`) and a stable code signature, or every unsigned rebuild prompts again (EXT-028). Both need a product decision.

### EXT-054 — Frontend state edge cases: gate bypass, IPC in state updaters
- **Category:** 5 Architectural drift.
- **Description:**
  - The settings-error refetch calls raw `setData(fresh)`, bypassing the revision gate (`App.tsx:479-485`).
  - A poll event carrying the commit's revision can cause the commit payload to be dropped as equal-revision, so clamped values do not show until the next revision (`:203-217`; SUSPECTED).
  - `handleToggleMiniMode` calls IPC inside a `setState` updater (`:504-511`), which runs twice under dev StrictMode.
  - Several handlers capture snapshots inside updaters (`:841-869`).
- **SYS / FEAT:** SYS-016 · FEAT-017, 036.
- **Evidence class:** SUSPECTED / INFERRED. **Confidence:** Medium.
- **Disposition:** INVESTIGATE (cover with App-level tests during Phase 1). **Effort:** S. **Priority:** P3. **Status:** OPEN.

---

## C2. Dead code investigation protocol — applied

| Mechanism | Result |
| :--- | :--- |
| Runtime registration | At `429030f`: 37 commands, all invoked from `api.ts` (script check). After Phase 1 (`4a0d73a`): 38, with `patch_settings` added. `update_settings` has no UI caller and is kept for compatibility, so it is a future removal candidate. |
| Dynamic imports | None in TS. |
| Conditional compilation | `cfg(target_os)` in `lib.rs`, `sound.rs`, `providers/*`; `cfg(test)`. Platform code is treated as conditionally used; Linux and Windows blocks were not compiled during this audit. |
| Feature flags | URL `?demo=1` (FEAT-039). |
| Serialization | All `models.rs` fields cross IPC or storage. The legacy `*_api_key` fields are still needed for migration (FEAT-043). |
| Migrations | `migrate_legacy_dir_if_needed` is intentionally dormant (EXT-021). |
| Build tooling | `scripts/*` consume `dist/` and write `docs/assets` and `src-tauri/icons`; conditionally used. |
| CSS | Token scan; dynamically built classes checked separately (`advisor-row is-${tone}` is covered). The result is heuristic. |

## C4–C5. Dispositions & lifecycle

**Dispositions:** RETAIN · DOCUMENT · INVESTIGATE · MEASURE · COMPLETE INTEGRATION · CONSOLIDATE · REFACTOR · ISOLATE · DEPRECATE · REMOVE CANDIDATE · MONITOR.

**Lifecycle:** OPEN → INVESTIGATING → ACCEPTED / DEFERRED / REJECTED → REMEDIATED (commit on `main`) → VERIFIED CLOSED (test or measurement) (or SUPERSEDED).

**A fix on an unmerged branch is not REMEDIATED.** When closing an entry, append the commit SHA on `main`, the verification performed, and the date. Never delete an entry; never reuse an id.

## C6. Value engineering (significant findings)

| EXT | Value today | Cost today | Recovery move |
| :--- | :--- | :--- | :--- |
| 001 / 030 | Positive feedback on success | False confidence after failures; support noise | Typed results; small, test-first |
| 002 | One simple command | Silent reverts of tray, snooze and mute | Partial patch under `write_lock` |
| 005 / 038 | Fast to add the first three providers | Each new provider needs ~15 edits; balance cards half-integrated | Provider metadata with capability flags |
| 024 | Everything in two files is easy to grep | Duplicated blocks already diverge | Split by domain after EXT-022 tests exist |
| 031 / 032 / 036 | Live balances without user effort | Repeated network calls and disk writes per poll; two clients | One balance service with cadence and backoff |
| 033 / 034 / 035 / 043 | Backup and key features | Plaintext secret path; fragile recovery; lost backups | Tighten sanitizers and operation ordering |
| 008 | — | Field failures are invisible | Rotating log |
| 016 | Exact Claude limits | Silent inertness when the toolkit is absent | Health state |
| 028 | Polished UI | No distribution path | Release decision |

## C7. Prioritisation rationale

Priority = f(user impact, likelihood, blast radius, confidence, effort):
- **P1:** likely, user-visible and misleading.
- **P2:** likely or high-blast-radius, or blocks safe change.
- **P3:** real but bounded, or needs investigation.
- **P4:** low impact or cosmetic.

No finding was raised to P0. EXT-033 is the closest, but it needs a hand-edited backup and self-corrects on the next start.

## C8. Reconciliation roadmap

### Phase 1 — Feedback & settings-write integrity (test-first) ✓ merged
- **EXT:** 001, 002, 030 (+ App-level tests toward 022; covers 054 where touched).
- **Objective:** No success after failure; no lost settings updates; no discarded Vault input.
- **Acceptance:**
  - (a) Every UI action that can fail leaves the error toast visible and shows no success.
  - (b) Interleaved partial settings updates all persist.
  - (c) A server-side settings change (tray, snooze) survives a UI edit made from a stale snapshot.
  - (d) A failed Vault save keeps the drawer and its input.
- **Verification:** Vitest + jsdom App-level tests with mocked `invoke` (written first and seen failing); Rust merge tests; a manual taken-hotkey check on each OS.
- **Rollback:** Revert; the settings file format is unchanged.
- **Outcome (2027-01-02, commit `4a0d73a`, merged to `main` in `9486ec1` via PR #2; CI passed on macOS and Windows):**
  - Acceptance (a)–(d) are met by automated tests. `src/App.feedback.test.tsx` has 17 tests: 14 failed on `429030f` and all pass after the fix. There are also 5 Rust `merge_settings_patch` tests.
  - Checks after the fix: Vitest 33/33, `tsc` clean, build OK, `cargo test` 69 passed / 3 ignored, `cargo check` 0 warnings, clippy 5 (unchanged).
  - Added dev dependency `jsdom@31.3.0`.
  - Still open: a manual taken-hotkey check on each OS; a concurrent `AppState` test (Phase 3).
  - Noted, not fixed: Hide on API-balance cards now saves cleanly but still has no effect (EXT-038, Phase 5).

### Phase 2 — Secret & backup integrity ✓ merged
- **EXT:** 033, 034, 035, 043, 052; investigate 053.
- **Acceptance:** Import never writes plaintext keys; the undo record survives a refusal; repair never overwrites a good `.bak`; key operations are ordered so that a failed save cannot lose a key.
- **Outcome (2027-01-02, commit `1b42733`, merged to `main` in `a226517` via PR #3):**
  - The four acceptance points are met. `EXT-033` and `EXT-035` are **VERIFIED CLOSED**; `EXT-034`, `EXT-043`, and `EXT-052` are **REMEDIATED** on `main` (command-level ordering statically inspected; Windows locked-file case compiled in CI).
  - EXT-053 investigated; a fix needs a product decision (see the entry).

### Phases 3–9 — Comprehensive Remediation Pass ← **on branch `phases-3-to-9-remediation` (pending merge)**
- **Phase 3 (Verification & CI — EXT-039, 022, 048, 051, 014, 002 residual):**
  - Added `ubuntu-latest` CI job + strict `cargo clippy --all-targets -- -D warnings` gate in `.github/workflows/ci.yml`; resolved all 11 clippy warnings.
  - Made `AppState::new` hermetic (no OS Keychain / D-Bus / PATH / `~/.claude` probes) and added 19 Rust tests + 2 frontend tests (total: **94 Rust + 35 Vitest = 129 passing tests**).
  - Hardened Codex `used_percent` parsing (`Option<f64>`), tightened `window_meta` (4h/5h/6h), and serialized `clear_usage_history`/`restore_usage_history` under `commit_lock` while merging post-clear samples.
- **Phase 4 (Network & Disk Efficiency — EXT-031, 032, 036, 041, 042, 013):**
  - Unified DeepSeek & OpenRouter balance APIs onto one shared client (`manual_sync.rs` + `balances.rs`) with failure backoff, 120s minimum cadence, and per-key reading reuse across live & linked Vault cards.
  - Eliminated unnecessary `manual_services.json` + `.bak` writes on unchanged sync ticks; added Linux keyring backoff + worker thread cap + locked balance card state; moved blocking startup probes off the main thread (`hydrate_startup_probes`); skipped unchanged `last_snapshot.json` rewrites and non-compacting full history clones.
- **Phase 5 (Provider Contract & Policy Consolidation — EXT-005, 038, 003, 004, 006, 007, 023, 045, 012 TSV):**
  - Added authoritative `ProviderMeta` catalog with capability flags in `DashboardPayload`; fixed Hide/Retry/Refresh on API-balance cards (including Settings re-enable and removing invalid "Copy CLI cmd").
  - Consolidated `DEFAULT_SETTINGS`, health threshold defaults (20/10), `isLongWindow`, burn-rate/depletion helpers, dynamic `lowest_<provider>` tray metrics, unified Vault expiring helpers (`resetAt ?? nextResetAt`), and tightened Antigravity TSV window classifier.
- **Phase 6 (Observability & Hardening — EXT-008, 037, 016, 027, 017, 050, 054):**
  - Added rotating diagnostic logger (`src-tauri/src/logging.rs` → `ai-arsenal.log`) and `ErrorBoundary.componentDidCatch`.
  - Surfaced OS `notificationPermission` status in Settings; protected user edits to Claude bridge via managed marker + cleaned stale telemetry on unlink; added 12h freshness cutoff (`stale`) for Claude alerts/reminders/tray; fixed Codex `clientInfo.version`, hidden-child shutdown, and RPC `method` filtering; honored `CLAUDE_CONFIG_DIR` / macOS `~/Library/Caches` / `XDG_CACHE_HOME`, cached all `.jsonl` paths in dir-mtime fast path, and added 15s scan timeout; fixed `App.tsx` revision gate rollback and StrictMode state-updater side effects.
- **Phase 7 (Validation & Structural Cleanup — EXT-024 dedup, 044, 046, 026):**
  - Unified `diff_settings_change` (fixing `apply_backup` failure-clearing divergence), tray boolean toggles, and graceful quit path; consolidated `sanitize_manual_service` across backup import & restore; validated `tray_metric`, `global_shortcut`, `snooze_until` (24h cap), and `muted_reset_cycles`; returned `Err` for `upsert_manual_service` on unknown id; restricted `last_poll_at` updates to full fleet polls.
- **Phases 8–9 (Docs, CSP, Dead Code, Isolation, Scripts — EXT-009, 029, 021, 025, 010, 020, 019, 011, 047, 049):**
  - Updated `README.md` (removed contradicted latency/wakeup/audit claims, added Platform Matrix, updated project tree), fixed code comments & tray labels, documented legacy migration intent.
  - Enabled strict Tauri CSP (`tauri.conf.json`), deduplicated `tauri.macos.conf.json` and lowered `minHeight` to 172 for Mini HUD, removed unused `@tauri-apps/plugin-autostart` & `@tauri-apps/plugin-notification` npm deps + tightened `capabilities/default.json`, split `demoData.ts` into a lazy-loaded Vite chunk, removed orphan CSS rules & dead code/desktop-only crate types, and hardened `scripts/install-linux.sh` (surgical `/proc` stop, `256x256` icon path, `--purge`).

### Phase 10 & Deferred Items (require product decisions or cross-OS verification)
- **EXT-053** (`INVESTIGATING`): Decide whether to accept/document macOS `/usr/bin/security` Keychain ACL or migrate to `security-framework` + code signing.
- **EXT-028** (`OPEN`): Product decision on release tagging, code signing, and auto-updater pipeline.
- **EXT-040** (`OPEN`): Windows `.cmd` shim grandchild cleanup (Job Object) — requires Windows runtime verification.
- **EXT-012** (partial): Global bucket-id prefixing with history migration (high-risk schema migration).
- **EXT-024** (partial): Full multi-file module decomposition of `lib.rs` and `monitor.rs`.
- **EXT-018** (`OPEN`): Measure manual refresh queueing behind an active full poll.

## Registry maintenance contract

- Allocate the next unused `EXT-NNN` (current max `EXT-054`). Never renumber or reuse.
- A new entry must fill every template field, or mark it UNKNOWN.
- REMEDIATED requires a commit **on `main`**. VERIFIED CLOSED requires a named passing test or a measurement.
- Update the FEAT and SYS back-references in the same change.
- Before recording a baseline, run `git fetch` and confirm the branch is up to date with `origin`.
