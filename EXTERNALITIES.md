# AI Arsenal — Engineering Externalities & Reconciliation Registry

> **Document type:** Investigation and decision registry (Phase 0). **It does not authorize deletion, refactoring, or any code change.** A "REMOVE CANDIDATE" disposition is not permission to delete.
> **Companion documents:** [ARCHITECTURE.md](ARCHITECTURE.md) (`SYS-*`, flows, invariants) · [FEATURES.md](FEATURES.md) (`FEAT-*`).
> **Authoritative for:** `EXT-*` findings, dispositions, priorities, value-engineering analysis, reconciliation roadmap.

| Field | Value |
| :--- | :--- |
| Baseline commit | `9abca8887a8d0f97945851f7323a6a30ea9c41ff` (`9abca88`, `main`, clean tree) |
| Investigation date | 2027-01-02 |
| Scope / exclusions / evidence labels / checks executed | See [ARCHITECTURE.md header](ARCHITECTURE.md#checks-executed-during-this-audit-at-baseline-9abca88) |

**Working definition (project-specific):** an *engineering externality* is an additional maintenance cost, operational risk, resource consumption, integration gap, or unintended consequence created by an implementation decision. The goal is to recover engineering value and reduce unnecessary complexity.

## Executive Summary

- **30 findings** (`EXT-001` … `EXT-030`). EXT-001…029 were identified in Phase 0; EXT-030 was found during Phase 1. **EXT-001, EXT-002 and EXT-030 are REMEDIATED** by Phase 1 (commit `5bfe33f` on branch `phase-1-feedback-settings-integrity`, not yet merged); all others are **OPEN**. No prior registry existed; no historical findings to preserve.
- **No P0** (no credible immediate data-loss, security-failure, or integrity risk found). Storage durability and concurrency are comparatively strong (invariants I-1…I-14 in ARCHITECTURE).
- **One P1:** the Settings UI can replace a real error with a success message (EXT-001) — users can be told a hotkey, login item, bridge, or CLI path was applied when it was not.
- **Dominant theme:** *policy and identity duplicated across the Rust/TS boundary* (EXT-003, 004, 005, 006, 023, 007) and *silent failure* (EXT-001, 008, 016). These inflate change cost for every new provider or threshold and make field failures undiagnosable.
- **Dead-code surface is small** (EXT-020): the non-test Rust build emits zero warnings; only a handful of unused exports, CSS selectors, and one unreferenced asset were found.
- **Highest-value next phase:** Phase 1 (feedback and settings-write integrity, test-first) — see [C8](#c8-reconciliation-roadmap).

### Counts

**By priority:** P0 0 · P1 1 · P2 7 · P3 18 · P4 4. (Open: P1 0 · P2 6 · P3 17 · P4 4.)

**By confidence:** High 19 · Medium 11 · Low 0.

**By primary category:**

| Category | Count | IDs |
| :--- | :---: | :--- |
| 1 Dead code candidates | 2 | EXT-020, EXT-021 |
| 2 Orphaned functionality | 0 | — (none found; every IPC command and `api.ts` export except one hook is consumed) |
| 3 Scattered functionality | 3 | EXT-003, EXT-005, EXT-015 |
| 4 Redundancy | 3 | EXT-004, EXT-006, EXT-023 |
| 5 Architectural drift | 4 | EXT-002, EXT-012, EXT-014, EXT-024 |
| 6 Experimental residue | 1 | EXT-019 |
| 7 Dependency waste | 1 | EXT-010 |
| 8 Verification debt | 1 | EXT-022 |
| 9 Documentation debt | 2 | EXT-009, EXT-029 |
| 10 Resource waste | 2 | EXT-013, EXT-018 |
| 11 Operational & maintenance liabilities | 11 | EXT-001, EXT-007, EXT-008, EXT-011, EXT-016, EXT-017, EXT-025, EXT-026, EXT-027, EXT-028, EXT-030 |
| 12 Stranded engineering investment | 0 primary | Secondary aspect of EXT-016 (bridge value depends on undetected loader) and EXT-028 (polished app with no distribution path) |

### Priority index

| ID | Title | Pri | Conf | Disposition |
| :--- | :--- | :---: | :---: | :--- |
| EXT-001 | Success toast overwrites IPC error toast — **REMEDIATED (Phase 1)** | P1 | High | REFACTOR |
| EXT-002 | Full-object settings writes from stale snapshots (lost updates) — **REMEDIATED (Phase 1)** | P2 | Medium | REFACTOR |
| EXT-003 | Health/threshold policy scattered and ignores user settings | P2 | High | CONSOLIDATE |
| EXT-005 | Provider identity hardcoded across layers; extensibility claim overstated | P2 | High | CONSOLIDATE |
| EXT-006 | Hand-maintained TS ↔ Rust contract | P2 | High | CONSOLIDATE |
| EXT-008 | No logging; ~84 discarded results | P2 | High | COMPLETE INTEGRATION |
| EXT-016 | Statusline bridge: undetected third-party dependency, silent code writes | P2 | High | COMPLETE INTEGRATION |
| EXT-022 | Verification debt in UI, IPC, tray, polling, alerts | P2 | High | COMPLETE INTEGRATION |
| EXT-004 | Divergent "long reset window" rules | P3 | High | CONSOLIDATE |
| EXT-007 | Tray-metric options coupled to external bucket ids | P3 | Medium | REFACTOR |
| EXT-009 | README claims unverified or contradicted | P3 | High | DOCUMENT |
| EXT-010 | Unused JS plugin packages; capability grants exceed usage | P3 | High | REMOVE CANDIDATE |
| EXT-011 | Content-Security-Policy disabled | P3 | Medium | INVESTIGATE |
| EXT-012 | Bucket ids used as global keys; TSV fallback heuristics | P3 | Medium | REFACTOR |
| EXT-014 | Clear-history vs concurrent poll can resurrect history on disk | P3 | Medium | INVESTIGATE |
| EXT-015 | Threshold-alert dedup not persisted; inconsistent with reminders | P3 | High | INVESTIGATE |
| EXT-017 | Codex persistent child: shutdown gap, id-space assumption, version literal | P3 | Medium | INVESTIGATE |
| EXT-018 | Single-flight poll lock causes head-of-line blocking | P3 | Medium | MEASURE |
| EXT-020 | Dead-code and residue candidates | P3 | High | REMOVE CANDIDATE |
| EXT-023 | Duplicated forecasting & formatting logic | P3 | High | CONSOLIDATE |
| EXT-024 | Low-cohesion `lib.rs`; analytics inside storage | P3 | High | REFACTOR |
| EXT-025 | Asymmetric platform support (Windows discovery, Linux paths) | P3 | Medium | DOCUMENT |
| EXT-026 | Manual service delete without confirm/undo; silent unknown-id upsert | P3 | High | REFACTOR |
| EXT-027 | Stale Claude telemetry presented as live | P3 | Medium | REFACTOR |
| EXT-029 | Code-comment drift | P3 | High | DOCUMENT |
| EXT-030 | Manual-service editor closes after a failed save — **REMEDIATED (Phase 1)** | P3 | High | REFACTOR |
| EXT-013 | History write amplification; effective retention < 7 d | P4 | Medium | MEASURE |
| EXT-019 | Demo-mode code and fixtures in production bundle | P4 | High | ISOLATE |
| EXT-021 | Dormant legacy data-dir migration | P4 | Medium | RETAIN |
| EXT-028 | No release/signing/update pipeline; floating toolchain | P4 | High | INVESTIGATE |

---

## C1–C3. Externality Registry

Field order for every entry: Category · Description · Paths/symbols · SYS · FEAT · Evidence · Counterevidence · Confidence · Current contribution · Maintenance burden · Operational consequences · Resource waste · Risk if unchanged · Risk of modification · Risk of removal · Disposition · Required verification · Effort · Priority · Status.

Effort scale (qualitative, no hour estimates): **S** small/localized · **M** multi-file · **L** cross-layer.

### EXT-001 — Success toast overwrites IPC error toast
- **Category:** 11 Operational liability (inconsistent error handling).
- **Description:** `App.runPayloadAction` catches IPC errors and calls `reportError` (sets error toast), then resolves normally. `SettingsTab` awaits these handlers and then unconditionally calls `flash()` → `App.reportSuccess`, which **clears the error toast** and shows a success message. The final state after a failed action is a success toast.
- **Paths/symbols:** `src/App.tsx::runPayloadAction`, `reportError`, `reportSuccess`, `handleSendTestAlert`, `handlePlayTestSound`; `src/components/SettingsTab.tsx` handlers for autostart toggle, global hotkey pills, Claude bridge toggle, agy/codex path **Save**, **Clear History**, **Test Sound**, **Reset Alert**, **Test Alert**.
- **SYS:** SYS-012, SYS-015, SYS-002. **FEAT:** FEAT-004, FEAT-007, FEAT-012, FEAT-013, FEAT-020, FEAT-022, FEAT-023.
- **Evidence:** OBSERVED by code trace; backend produces real errors on these paths (`update_settings` returns `Failed to register global shortcut …`; `set_autostart` maps plugin errors; `set_claude_bridge` propagates `fs` errors; `dispatch_notification` returns macOS permission hint).
- **Counterevidence:** Import and Save/Copy Backup correctly guard the flash on a success value. Not reproduced at runtime in this audit.
- **Confidence:** High (deterministic state sequence; last `setState` wins).
- **Current contribution:** Provides positive feedback on success.
- **Maintenance burden:** Low today; pattern will be copied into new settings.
- **Operational consequences:** User believes a hotkey/login item/bridge/path is active when it is not; support diagnosis is misled.
- **Resource waste:** None.
- **Risk if unchanged:** Medium — recurring silent misconfiguration.
- **Risk of modification:** Low — localized UI contract change (handlers return success boolean or rethrow).
- **Risk of removal:** N/A.
- **Disposition:** REFACTOR.
- **Required verification:** Component test with a rejecting IPC mock asserting error toast persists and no success toast; manual check with a taken hotkey.
- **Effort:** S. **Priority:** P1. **Status:** REMEDIATED (Phase 1, 2027-01-02; commit `5bfe33f` on branch `phase-1-feedback-settings-integrity`).
- **Resolution:** `App.runPayloadAction`, `handleRefresh`, `handlePlayTestSound` and `handleSendTestAlert` now resolve `true`/`false`; every `SettingsTab` action shows its success toast only on `true` (sound previews after a failed settings write are also skipped). Verified by `src/App.settings.test.tsx` (9 failure cases + 1 success control) — all 9 failure cases failed before the fix and pass after. **Outstanding for VERIFIED CLOSED:** manual check with a hotkey already taken by another app on macOS and Windows.

### EXT-002 — Full-object settings writes from stale snapshots (lost updates)
- **Category:** 5 Architectural drift (multiple writers, full-state replacement).
- **Description:** `update_settings` replaces the entire `AppSettings`. `SettingsTab.patch` builds `{...settings, ...partial}` from the **props at render time**; `App.handleTogglePin` does the same from `data.settings`. Tray menu toggles (`MENU_NOTIFICATIONS`, `MENU_SOUND`, `MENU_RESET_REMINDERS`) mutate settings server-side concurrently. A UI save built from a snapshot predating a tray toggle or a previous in-flight UI save reverts those fields.
- **Paths/symbols:** `lib.rs::update_settings`, tray `on_menu_event` handlers; `SettingsTab.tsx::patch`; `App.tsx::handleTogglePin`, `handleUpdateSettings`.
- **SYS:** SYS-001, SYS-002, SYS-012, SYS-015. **FEAT:** FEAT-009, FEAT-020, FEAT-024.
- **Evidence:** OBSERVED full-object API and client-side merge; `write_lock` serializes writes but does not detect staleness.
- **Counterevidence:** Tray toggles emit `state-updated`, so the window of staleness is short; the revision gate keeps UI state current between actions. Not reproduced.
- **Confidence:** Medium (INFERRED race).
- **Current contribution:** Simple single command for all settings.
- **Maintenance burden:** Every new setting inherits the race.
- **Operational consequences:** Occasional silently reverted toggle (e.g., notifications re-enabled).
- **Resource waste:** None.
- **Risk if unchanged:** Low–Medium. **Risk of modification:** Medium (IPC contract change). **Risk of removal:** N/A.
- **Disposition:** REFACTOR (partial-patch command or optimistic-concurrency check using `revision`).
- **Required verification:** Rust test applying two patches concurrently; UI test issuing rapid successive patches.
- **Effort:** M. **Priority:** P2. **Status:** REMEDIATED (Phase 1, 2027-01-02; commit `5bfe33f` on branch `phase-1-feedback-settings-integrity`).
- **Resolution:** New command `patch_settings` takes only the changed fields; `commit_settings` reads the current settings **under `write_lock`** and `merge_settings_patch` applies the patch (unknown keys and wrong types are rejected; `null` clears optional fields). The UI (`SettingsTab.patch`, `App.handleTogglePin`) now sends only changed fields via `api.patchSettings`. `update_settings` (full replace) remains registered for compatibility but has no caller in the bundled UI. Verified by 5 Rust tests (`settings_patch_*`, `interleaved_settings_patches_both_persist`, `empty_settings_patch_is_a_no_op`) and 3 UI tests (interleaved edits, tray toggle during stale snapshot, header pin toggle) — the 3 UI tests failed before the fix. **Outstanding:** no Rust test drives two real `patch_settings` calls concurrently through `AppState` (needs an `AppHandle` test harness — Phase 2).

### EXT-003 — Health/threshold policy scattered and ignores user settings
- **Category:** 3 Scattered functionality.
- **Description:** The same "how healthy is this quota" policy is implemented with different hardcoded constants in at least six places, none reading the user's `warnThresholdPct` / `criticalThresholdPct` / `resetReminderMinRemainingPct`:
  - `tray_icon.rs::render_quota_tray_icon` ring color ≥50 / ≥20.
  - `format.ts::getHealthColor` ≥0.5 / ≥0.2 (tested).
  - `ArsenalSlidebar` low <0.2, warn <0.35.
  - `TacticalAdvisor` low <0.22, reserve ≥0.45, expiring ≥10 %, hot ETA <2.2 h, rate >0.5.
  - `ResetHorizon` urgent ≥10 %.
  - `ManualServicesTab.poolSummary` default 20 %.
- **SYS:** SYS-005, SYS-013, SYS-014. **FEAT:** FEAT-008, FEAT-011, FEAT-014, FEAT-015, FEAT-016, FEAT-018.
- **Evidence:** OBSERVED constants in each file.
- **Counterevidence:** Some divergence may be intentional design (advisor heuristics ≠ alert thresholds). No decision record either way.
- **Confidence:** High.
- **Current contribution:** Consistent-looking defaults (20 % appears in several).
- **Maintenance burden:** Changing a threshold requires edits in Rust and TS with no shared test.
- **Operational consequences:** A user who sets warn = 40 % sees green/amber UI and tray colors unrelated to when they get alerted; UI urgency (10 %) disagrees with reminder rule (default 1 %).
- **Resource waste:** None.
- **Risk if unchanged:** Medium (user trust, drift). **Risk of modification:** Low–Medium (visual changes). **Risk of removal:** N/A.
- **Disposition:** CONSOLIDATE (single policy source; decide which heuristics are intentionally independent).
- **Required verification:** Product decision on intended semantics; snapshot tests of color bands.
- **Effort:** M. **Priority:** P2. **Status:** OPEN.

### EXT-004 — Divergent "long reset window" rules
- **Category:** 4 Redundancy (divergent implementations).
- **Description:** Rust `monitor.rs::is_long_reset_window` accepts `weekly|monthly|daily|7d|30d|1d`, any `Nd≥1`, `Nh≥24`, or names containing week/month/7-day. `ResetHorizon.tsx` uses `window === "weekly" | "monthly" | "7d"` only. Buckets such as `1d`, `24h`, or Codex `window_meta`-generated `Nh` windows get reminders but no Horizon urgency pulse.
- **SYS:** SYS-004, SYS-013. **FEAT:** FEAT-011, FEAT-016.
- **Evidence:** OBSERVED. **Counterevidence:** Current providers mostly emit `5h`/`weekly`, so divergence is latent. **Confidence:** High.
- **Current contribution / burden / consequences:** Works for today's data; inconsistent visuals for other windows.
- **Resource waste:** None. **Risk unchanged:** Low. **Risk modification:** Low. **Risk removal:** N/A.
- **Disposition:** CONSOLIDATE (ship `isLongWindow` per bucket in payload, or reuse `expiringQuotas`).
- **Required verification:** Unit test across window strings in both layers.
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-005 — Provider identity hardcoded across layers; extensibility claim overstated
- **Category:** 3 Scattered functionality (secondary: 9 Documentation debt).
- **Description:** README states a new `UsageProvider` "automatically gets … Arsenal Pulse ring integration, Tactical Advisor routing, Reset Horizon timeline nodes, … menu bar summaries". Generic rendering does work, but provider-specific knowledge is duplicated in: `monitor.rs::short_provider_name`, `find_tray_metric` (`lowest_antigravity|codex|claude`), `LiveProvidersTab.tsx::{providerIcon, shortProviderLabel}`, `ExpiringResetBanner` inline map, `TacticalAdvisor.tsx::shortName`, `ResetHorizon.tsx` inline map, `SettingsTab.tsx` tray-metric `<option>`s, `App.tsx` keys `1/2/3` index, Claude-only bridge hint, and tooltip text "Monitoring Antigravity, Codex & Claude". Short names disagree ("AGY" vs "Antigravity").
- **SYS:** SYS-005, SYS-006, SYS-013, SYS-015. **FEAT:** FEAT-007, FEAT-008, FEAT-014, FEAT-015, FEAT-016.
- **Evidence:** OBSERVED. README claim: CONTRADICTED for tray metric options, short names, icons, keyboard focus beyond 3.
- **Counterevidence:** Fallbacks exist (`_ => fallback` name, `Sparkles` icon), so a new provider renders. **Confidence:** High.
- **Current contribution:** Tailored labels for the three shipped providers.
- **Maintenance burden:** ~8 edit sites per new provider.
- **Consequences:** Inconsistent naming; incomplete tray-metric support for new providers.
- **Resource waste:** None. **Risk unchanged:** Medium for roadmap velocity. **Risk modification:** Low–Medium. **Risk removal:** N/A.
- **Disposition:** CONSOLIDATE (provider metadata in `ProviderSnapshot` or trait) + DOCUMENT (correct README).
- **Required verification:** Add a fake provider in a test build and confirm all surfaces.
- **Effort:** M. **Priority:** P2. **Status:** OPEN.

### EXT-006 — Hand-maintained TS ↔ Rust contract
- **Category:** 4 Redundancy.
- **Description:** `src/types.ts` mirrors `models.rs` by hand; `App.tsx::DEFAULT_SETTINGS` and `demoData.ts` settings duplicate `AppSettings::default()`; enum-like strings (`theme`, `unit`, `displayMode`, `notificationSoundStyle`, `trayMetric`) are listed in TS constants and again in Rust `clean_settings`/sanitizers. TS `ProviderSnapshot.status` is widened to `string`.
- **SYS:** SYS-002, SYS-012, SYS-016. **FEAT:** FEAT-020, FEAT-027 (and all payload consumers).
- **Evidence:** OBSERVED; no codegen tool in either manifest.
- **Counterevidence:** Types currently match field-for-field (OBSERVED comparison). `tsc` passes. **Confidence:** High.
- **Current contribution:** Working typed IPC.
- **Maintenance burden:** Every DTO change requires 2–4 synchronized edits with no compile-time link.
- **Consequences:** Silent `undefined` fields or rejected payloads on drift (serde rejects missing non-default fields in commands).
- **Resource waste:** None. **Risk unchanged:** Medium. **Risk modification:** Medium (tooling). **Risk removal:** N/A.
- **Disposition:** CONSOLIDATE (generate TS from Rust, or add a contract test that round-trips a fixture through both).
- **Required verification:** Contract test in CI.
- **Effort:** M. **Priority:** P2. **Status:** OPEN.

### EXT-007 — Tray-metric options coupled to external bucket ids
- **Category:** 11 Hidden coupling.
- **Description:** Settings offers `gemini-5h`, `gemini-weekly`, `3p-5h`, `codex-5h`, `codex-weekly`, `claude-5h`, `claude-weekly`. Antigravity ids come verbatim from the `agy` CLI; Codex ids derive from `limit_id` slug + window (`codex-5h` only when `limitId` is `codex` and window ≈5h). Unknown ids silently fall back to `lowest_all` (`find_tray_metric`). There is a `3p-5h` option but no `3p-weekly`.
- **SYS:** SYS-005, SYS-007, SYS-008, SYS-015. **FEAT:** FEAT-001, FEAT-008.
- **Evidence:** OBSERVED (`SettingsTab.tsx` `<select>`, `find_tray_metric`, `snapshot_to_group`). Whether `agy` actually emits `3p-5h` is UNKNOWN (only test fixtures show `gemini-*`).
- **Counterevidence:** Fallback prevents a broken icon. **Confidence:** Medium.
- **Consequences:** User picks a metric that silently shows something else.
- **Resource waste:** None. **Risk unchanged:** Low. **Risk modification:** Low. **Risk removal:** Low.
- **Disposition:** REFACTOR (populate options from live bucket ids in payload; indicate fallback).
- **Required verification:** Capture real `agy usage --json` / Codex output (live, with consent).
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-008 — No logging; ~84 discarded results
- **Category:** 11 Missing observability.
- **Description:** No `log`/`tracing`/`println!`/`console.*` anywhere (OBSERVED grep). 84 `let _ =` in Rust (lib 32, monitor 18, storage 16, sound 7, codex 7, claude 3, providers/mod 1). Silent paths include: automatic notification failures, history/reminder save failures, tray updates, watcher setup failures (`spawn_claude_telemetry_watcher` returns), provider task panics (dropped in `poll_once`), boot-time hotkey registration, tray toggle persistence failure, bridge auto-upgrade failure.
- **SYS:** all Rust subsystems. **FEAT:** FEAT-005, FEAT-006, FEAT-010, FEAT-011, FEAT-022, FEAT-025 (import silently keeps the previous hotkey when the restored one cannot be registered).
- **Evidence:** OBSERVED counts (grep). **Counterevidence:** Many ignored results are genuinely best-effort UI calls. **Confidence:** High.
- **Current contribution:** Keeps the app quiet and resilient.
- **Maintenance burden:** Field bugs cannot be diagnosed; users have no diagnostics bundle.
- **Consequences:** "It just stopped updating Claude" is unexplainable.
- **Resource waste:** None. **Risk unchanged:** Medium. **Risk modification:** Low (additive). **Risk removal:** N/A.
- **Disposition:** COMPLETE INTEGRATION (minimal rotating file log; surface watcher/notification health in payload).
- **Required verification:** Fault-injection tests (unwritable app dir, missing `~/.claude`).
- **Effort:** M. **Priority:** P2. **Status:** OPEN.

### EXT-009 — README claims unverified or contradicted
- **Category:** 9 Documentation debt.
- **Description / evidence:**

| README claim | Status | Evidence |
| :--- | :--- | :--- |
| "Tests 34 Passing" | VERIFIED at `9abca88` | 29 Rust + 5 Vitest passed in this audit |
| Watcher "`<200ms`" | CONTRADICTED | `spawn_claude_telemetry_watcher` sleeps 250 ms before acting, then enforces ≥1 s spacing |
| "Zero Idle Wakeups … replaces 1s polling" | CONTRADICTED (partial) | Poll loop still wakes ≤ every 120 s and polls CLIs each interval; watcher covers only Claude telemetry |
| Codex "`<50ms` reads" | UNVERIFIED | Not measured |
| "5.7 MB" macOS app | UNVERIFIED | Not built in this audit |
| "npm audit 0 vulnerabilities" | UNVERIFIED | Requires network; not run |
| New provider "automatically gets" Pulse/Advisor/Horizon/menu summaries | CONTRADICTED (partial) | EXT-005 |
| "Four Crafted Themes" vs "5 Built-In Themes" | Inconsistent wording | 4 named + System |
| Project structure tree | Incomplete | omits `types.ts`, `demoData.ts`, `main.tsx`, `demo` mode |

- **SYS:** SYS-017. **FEAT:** FEAT-006, FEAT-021, FEAT-027. **Confidence:** High.
- **Consequences:** Readers over-trust performance claims. **Risk unchanged:** Low. **Risk modification:** None. **Risk removal:** N/A.
- **Disposition:** DOCUMENT (restate as measured or remove numbers; add "how measured").
- **Required verification:** Measurements if numbers are kept.
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-010 — Unused JS plugin packages; capability grants exceed usage
- **Category:** 7 Dependency waste (secondary: least-privilege).
- **Description:** `package.json` depends on `@tauri-apps/plugin-autostart` (2.7.0) and `@tauri-apps/plugin-notification` (2.8.1); neither is imported in `src/` (OBSERVED grep). All autostart/notification use is Rust-side. `capabilities/default.json` grants `notification:default`, `autostart:default`, `core:window:allow-hide`, `allow-show`, `allow-set-focus` to the webview, which never calls those JS APIs (it uses the `hide_window` command). `core:window:allow-start-dragging` **is** needed for `data-tauri-drag-region`.
- **SYS:** SYS-012, SYS-017. **FEAT:** FEAT-012, FEAT-023, FEAT-024.
- **Evidence:** OBSERVED imports and capability file.
- **Counterevidence:** Whether Rust-side plugin calls depend on these ACL entries is INFERRED not to (Tauri v2 ACL gates webview IPC) — must be verified. **Confidence:** High (unused packages); Medium (permission necessity).
- **Current contribution:** None observed.
- **Maintenance burden:** Two extra packages to audit/upgrade; broader webview privilege than needed.
- **Resource waste:** Install size (unmeasured); bundle impact likely nil (tree-shaken, unimported).
- **Risk unchanged:** Low. **Risk of modification/removal:** Low, reversible.
- **Disposition:** REMOVE CANDIDATE (packages), INVESTIGATE (permissions).
- **Required verification:** Remove in a branch; `npm run build`, `tauri build`; manually verify notifications, autostart toggle, hide/show, drag on macOS + Windows.
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-011 — Content-Security-Policy disabled
- **Category:** 11 Operational liability (security hardening).
- **Description:** `tauri.conf.json` sets `"csp": null`. The webview renders strings from external CLIs and user input (React-escaped).
- **SYS:** SYS-012, SYS-017. **FEAT:** all UI.
- **Evidence:** OBSERVED. **Counterevidence:** No remote content, no `dangerouslySetInnerHTML` found, React escaping, local-only app. **Confidence:** Medium (impact low).
- **Risk unchanged:** Low (defense-in-depth gap). **Risk of modification:** Low–Medium (inline styles via `style=` props are used widely; a strict CSP must allow them).
- **Disposition:** INVESTIGATE (define a CSP compatible with Vite output and inline style attributes).
- **Required verification:** Run app with CSP; check console for violations on all tabs/themes.
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-012 — Bucket ids used as global keys; TSV fallback heuristics
- **Category:** 5 Architectural drift (unenforced invariant I-15).
- **Description:** `bucket.id` keys history, burn rates, `alert_levels_sent`, `reset_reminders_sent`, tray metric, and UI maps, but is not namespaced by provider. Antigravity ids are whatever the CLI returns. `parse_tsv_fallback` builds `"{group}-{window}"` where window is `5h` if the name contains "five" **or the character "5"**, else `weekly`/`custom` — two `custom` buckets in one group collide; names like "Weekly (2025)" would be classed `5h`.
- **SYS:** SYS-003, SYS-004, SYS-007, SYS-010. **FEAT:** FEAT-001, FEAT-010, FEAT-011, FEAT-013.
- **Evidence:** OBSERVED. **Counterevidence:** JSON path (primary) passes CLI ids; TSV is a fallback; collisions unobserved. **Confidence:** Medium.
- **Consequences if triggered:** merged/corrupted sparkline, suppressed or duplicated alerts.
- **Risk unchanged:** Low. **Risk modification:** Medium (changing ids orphans existing history — migration needed). **Risk removal:** N/A.
- **Disposition:** REFACTOR (namespace keys `provider:bucket` at the monitor layer; tighten heuristic).
- **Required verification:** Tests with colliding ids; history migration test.
- **Effort:** M. **Priority:** P3. **Status:** OPEN.

### EXT-013 — History write amplification; effective retention < 7 days
- **Category:** 10 Resource waste (unmeasured).
- **Description:** Any changed bucket (or 300 s heartbeat) triggers a full rewrite + `fsync` of `history.json` (compact JSON, up to 1000 samples × N buckets), plus a full in-memory clone. With the 1000-sample cap and 288 heartbeats/day, a steady bucket retains ~3.5 days, not `HISTORY_RETENTION_DAYS = 7` (the code comment acknowledges "~3.5–7d"). Only the last 24 h/3 h are used for sparkline/burn rate.
- **SYS:** SYS-010. **FEAT:** FEAT-013, FEAT-026.
- **Evidence:** OBSERVED constants; sizes/IO **not measured**. **Counterevidence:** Data volume is small in absolute terms (INFERRED < ~1 MB). **Confidence:** Medium.
- **Disposition:** MEASURE (file size, write frequency, fsync latency on APFS/NTFS) before any change.
- **Risk unchanged:** Low. **Risk modification:** Low–Medium.
- **Effort:** S (measure). **Priority:** P4. **Status:** OPEN.

### EXT-014 — Clear-history vs concurrent poll can resurrect history on disk
- **Category:** 5 Architectural drift (lock scope mismatch).
- **Description:** `clear_usage_history` takes `write_lock`, obtains seq N, writes an empty file, **then** clears memory. `apply_snapshots` does not take `write_lock`. If a poll applies between the disk clear and the memory clear, it records onto the old in-memory history, gets seq N+1 (> N), and persists the old samples; the subsequent memory clear leaves disk and memory inconsistent until the next history write. A quit in that window restores cleared history on next launch.
- **SYS:** SYS-003, SYS-010. **FEAT:** FEAT-013.
- **Evidence:** OBSERVED lock usage; race SUSPECTED (not reproduced). The existing test covers the *reverse* ordering (older write after newer clear).
- **Confidence:** Medium. **Risk unchanged:** Low (narrow window, self-heals on next write). **Risk modification:** Low.
- **Disposition:** INVESTIGATE (clear memory and take seq under one `inner` lock, or have `apply_snapshots` observe a clear epoch).
- **Required verification:** Deterministic interleaving test.
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-015 — Threshold-alert dedup not persisted; inconsistent with reminders
- **Category:** 3 Scattered functionality (state policy fragmentation).
- **Description:** `reset_reminders_sent` is persisted (`notification_state.json`) but `alert_levels_sent` (warn/critical + manual) is memory-only. After every restart (including daily login autostart), buckets already below threshold re-alert; manual alerts are only evaluated on edit. Backup import prunes only `manual:` keys.
- **SYS:** SYS-003, SYS-004. **FEAT:** FEAT-010, FEAT-019.
- **Evidence:** OBSERVED (`AppState::new` initializes `alert_levels_sent: HashMap::new()`).
- **Counterevidence:** Re-alerting on launch may be desirable (no decision record). **Confidence:** High (behavior), Unknown (intent).
- **Disposition:** INVESTIGATE (decide intended behavior; then persist or document).
- **Risk unchanged:** Low (notification noise). **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-016 — Statusline bridge: undetected third-party dependency, silent code writes
- **Category:** 11 Hidden coupling to external environment (secondary: 12 Stranded investment).
- **Description:** The bridge only works if a third-party loader (`statusline-toolkit`, named in README and the bridge docstring) executes `~/.claude/statusline-plugins/*.py` and calls `segment()` with Claude Code's statusline stdin. The app (a) never detects the loader or Python, (b) equates "installed" with "file exists" (`is_bridge_installed`), so the UI can show "BRIDGE READY — will populate automatically on your next prompt" indefinitely, and (c) **silently overwrites** the Python file at every startup if its content differs (`upgrade_bridge_plugin_if_outdated`), including user edits. README gives no install instructions for the loader.
- **SYS:** SYS-009, SYS-003. **FEAT:** FEAT-004, FEAT-006.
- **Evidence:** OBSERVED code; loader dependency INFERRED from README + docstring; loader contract UNKNOWN.
- **Counterevidence:** Bridge is opt-in; local-logs fallback still provides FEAT-003. **Confidence:** High.
- **Current contribution:** Only path to exact Anthropic 5h/7d %.
- **Stranded-investment view:** The bridge, watcher (FEAT-006), and expired-window logic deliver value only for users with the loader; for others the investment is idle.
- **Consequences:** Confusing "armed" state; writes executable code into another tool's directory (trust boundary TB-3).
- **Risk unchanged:** Medium. **Risk modification:** Low. **Risk removal:** High (loses FEAT-004 value).
- **Disposition:** COMPLETE INTEGRATION (detect loader/telemetry freshness, show "no data received since install", document setup, only upgrade files with a known previous hash).
- **Required verification:** Test with and without loader installed; confirm no overwrite of modified file.
- **Effort:** M. **Priority:** P2. **Status:** OPEN.

### EXT-017 — Codex persistent child: shutdown gap, id-space assumption, version literal
- **Category:** 11 Operational liability.
- **Description:** (a) `shutdown_codex_client_sync` (called on `RunEvent::Exit`) uses `try_lock`; if a poll holds `CODEX_CONN`, the child is not killed there, and the static is never dropped, so `kill_on_drop` does not fire — orphan `codex app-server` possible when exit bypasses the async path (SUSPECTED). (b) The stdout reader resolves any message carrying a numeric `id` matching a pending request, without checking for `method` — a server-initiated request reusing the same id space would be misrouted as an "empty RPC payload" error (SUSPECTED; `account/rateLimits/read` likely never triggers server requests). (c) `clientInfo.version` is the literal `"0.1.0"`, duplicated from `package.json`/`Cargo.toml`. (d) Long-lived child memory unmeasured.
- **SYS:** SYS-008, SYS-001. **FEAT:** FEAT-002.
- **Evidence:** OBSERVED code. **Counterevidence:** Normal quit path awaits `shutdown_codex_client()` first. **Confidence:** Medium.
- **Disposition:** INVESTIGATE (+ MEASURE child RSS).
- **Required verification:** Quit during an in-flight RPC and check for orphan process; inspect Codex app-server protocol docs for server→client requests.
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-018 — Single-flight poll lock causes head-of-line blocking
- **Category:** 10 Resource waste / latency.
- **Description:** `poll_once` and `poll_single_provider` share `poll_lock`. A full poll waits for the slowest provider (agy 15 s timeout, Codex 12 s). A Claude telemetry event during that time waits the full duration, undermining FEAT-006's fast path. `refresh_now` also waits.
- **SYS:** SYS-003. **FEAT:** FEAT-002, FEAT-005, FEAT-006.
- **Evidence:** OBSERVED locks and timeouts; real latency not measured. **Counterevidence:** Healthy CLIs respond quickly (UNKNOWN). **Confidence:** Medium.
- **Disposition:** MEASURE (provider latency distribution) before redesigning (per-provider locks / apply-as-ready).
- **Effort:** S (measure) / M (change). **Priority:** P3. **Status:** OPEN.

### EXT-019 — Demo-mode code and fixtures in production bundle
- **Category:** 6 Experimental residue (intentional tooling).
- **Description:** `demoData.ts` (329 LOC) and `isBrowserDemoMode()` branches in every `api.ts` function ship in the production bundle. Demo fixtures include a hardcoded Windows path (`C:\Users\demo\Downloads\…`) and no-op import/clear. Without `?demo=1`, running `npm run dev` in a normal browser yields IPC errors.
- **SYS:** SYS-016, SYS-012. **FEAT:** FEAT-027, FEAT-028.
- **Evidence:** OBSERVED. **Counterevidence:** Runtime-gated by absence of `__TAURI_INTERNALS__` — cannot activate inside the desktop app; used by the showcase capture script. **Confidence:** High.
- **Current contribution:** Enables reproducible screenshots/GIFs and UI development without CLIs.
- **Disposition:** ISOLATE (build-time flag or separate entry) — RETAIN the capability.
- **Risk of removal:** Breaks FEAT-028. **Effort:** S. **Priority:** P4. **Status:** OPEN.

### EXT-020 — Dead-code and residue candidates
- **Category:** 1 Dead code candidates.
- **Items (each classified per C2):**

| Item | Path / symbol | Classification | Evidence |
| :--- | :--- | :--- | :--- |
| Unused hook export | `src/components/ClockText.tsx::useWallClockMs` | Likely unused (no import in `src/`; not a public library) | grep |
| Stale lint suppression | `providers/mod.rs` `#[allow(dead_code)]` on `UsageProvider::id` | Confirmed unnecessary — `id()` is used by `monitor.rs::poll_single_provider` | code |
| Vestigial cache key | `providers/mod.rs::CACHED_CLI_BINS` key `(String, Option<String>)`; second element always `None` | Confirmed always-None within inspected scope | `resolve_cli_binary` |
| Orphan CSS selectors | `.backup-actions-grid` (last TSX use `8837880`), `.filter-active-bar`, `.filter-clear-btn` (last `84adf53`), `.toast-banner` (last `00b143d`) in `src/styles.css` | Likely unused (string search; dynamic class construction checked — `is-cyan` excluded as dynamic) | heuristic scan + `git log -S` |
| Unreferenced asset | `docs/assets/hero-banner.svg` (not in README, not produced by scripts) | Likely unused (external links to raw GitHub URL possible — UNKNOWN) | grep |
| Script-only asset | `docs/assets/hero-banner.png` (produced by `capture-showcase.mjs`; README now uses `.gif`) | Conditionally used | grep |
| Clippy lints | complex type, collapsible `if`, same-type cast | Cleanup | `cargo clippy` |

- **SYS:** SYS-006, SYS-012, SYS-017. **FEAT:** FEAT-007, FEAT-028, FEAT-031.
- **Counterevidence:** Assets may be hot-linked externally; CSS may be intended for upcoming UI. **Confidence:** High.
- **Burden:** Small. **Resource waste:** ~8 KB svg; negligible CSS.
- **Risk unchanged:** Low. **Risk of removal:** Low (reversible via git).
- **Disposition:** REMOVE CANDIDATE.
- **Required verification:** Build + visual check of all tabs/themes; search GitHub/external docs for asset links.
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-021 — Dormant legacy data-dir migration
- **Category:** 1 Dead code candidate (historical compatibility).
- **Description:** `storage.rs::migrate_legacy_dir_if_needed` copies files from a sibling `com.aiarsenal.app` directory. The identifier is `com.aiarsenal.monitor` in the initial commit `f33ac1f`; `com.aiarsenal.app` never appears as the configured identifier in git history. The migration (present since `f33ac1f`) therefore serves only pre-repository builds, if any.
- **SYS:** SYS-010. **FEAT:** FEAT-032.
- **Evidence:** OBSERVED (`git log -S"com.aiarsenal.app"` → `f33ac1f` only). **Counterevidence:** Pre-repository installs on the author's or testers' machines are possible (UNKNOWN). **Confidence:** Medium.
- **Classification (C2):** Intentionally dormant.
- **Current cost:** one `exists()` check at startup — negligible.
- **Disposition:** RETAIN (document intent; optionally set a removal date after confirming no legacy installs).
- **Required verification for removal:** Confirm with maintainer that no `com.aiarsenal.app` installs exist.
- **Effort:** S. **Priority:** P4. **Status:** OPEN.

### EXT-022 — Verification debt
- **Category:** 8 Verification debt.
- **Description:** Strong unit tests exist for reminders, storage recovery, sanitizers, parsers, and WAV synthesis. Untested: all React components (only `format.ts` tested), IPC command handlers (`update_settings`, `import_backup_json` rollback, manual service commands), threshold alert loop, tray icon renderer and metric selection, poll loop/watcher, Codex connection lifecycle, Antigravity JSON → group mapping (the fixture test parses structs but does not run the mapping inside `fetch_antigravity`), Windows rename retry. Live tests are `#[ignore]` and never run in CI. No Linux CI although `cfg(not(windows/macos))` paths exist. No lint gate (`clippy`, `eslint`) in CI.
- **SYS:** all. **FEAT:** FEAT-001, FEAT-003, FEAT-010, FEAT-030; every feature marked STATICALLY INSPECTED — see [FEATURES B4](FEATURES.md#b4-feature-traceability).
- **Evidence:** OBSERVED test inventory; VERIFIED existing tests pass. **Confidence:** High.
- **Consequences:** EXT-001/002/014 would not be caught; UI regressions found only manually.
- **Disposition:** COMPLETE INTEGRATION (targeted tests first for P1/P2 findings; extract pure mapping functions for testability).
- **Risk of modification:** Low (additive). **Effort:** M–L. **Priority:** P2. **Status:** OPEN.

### EXT-023 — Duplicated forecasting & formatting logic
- **Category:** 4 Redundancy.
- **Description:** Burn-rate threshold `0.15 %/h` appears in `storage::compute_burn_rates`, `LiveProvidersTab::BucketCard`, and `Sparkline`. "Depletes before reset" is computed twice with different inputs: `BucketCard` uses backend `estimatedHoursLeft` (from last history point), `Sparkline` recomputes from the last sparkline point — they can disagree on the same card. Token formatting exists in Rust `claude.rs::format_tokens` and TS `formatCompactTokens`. Reset-clock formatting exists in Rust (`format_local_reset_hint`) and TS (`formatLocalResetClock`) for different surfaces (justified).
- **SYS:** SYS-010, SYS-013, SYS-009. **FEAT:** FEAT-013, FEAT-014.
- **Evidence:** OBSERVED. **Counterevidence:** Notification text needs Rust-side formatting. **Confidence:** High.
- **Disposition:** CONSOLIDATE (ship `depletesBeforeReset` from backend; single constant).
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-024 — Low-cohesion `lib.rs`; analytics inside storage
- **Category:** 5 Architectural drift (cohesion / change propagation).
- **Description:** `lib.rs` (1441 LOC) combines host bootstrap, tray menu, window positioning, all commands, and sanitizers. Three tray toggle handlers (`MENU_NOTIFICATIONS`, `MENU_SOUND`, `MENU_RESET_REMINDERS`) are near-identical; the "reminder_activated / paths_changed / needs_poll / diagnostics / tray update" block is duplicated between `update_settings` and `import_backup_json`. `compute_burn_rates`/`downsample_points` (analytics) live in `storage.rs`.
- **SYS:** SYS-001, SYS-002, SYS-010. **FEAT:** FEAT-009, FEAT-013, FEAT-020, FEAT-024, FEAT-025.
- **Evidence:** OBSERVED. **Counterevidence:** Single-developer project; duplication is readable. **Confidence:** High.
- **Consequences:** Fixes (e.g., EXT-002) must be applied in 4–5 places.
- **Disposition:** REFACTOR (extract `apply_settings_change`, a generic `toggle_setting`, and `commands`/`host`/`analytics` modules) — after tests (EXT-022).
- **Risk of modification:** Medium (touches most commands). **Effort:** M. **Priority:** P3. **Status:** OPEN.

### EXT-025 — Asymmetric platform support
- **Category:** 11 Operational liability (environment-dependent behavior).
- **Description:** Windows CLI discovery does not augment `PATH` and checks 2 candidate paths per CLI (macOS: 4–7 plus nvm/volta/bun/asdf/mise dirs). Linux has compiled fallbacks (silent sound no-op, inotify watcher) but no CI job and no documentation of support status. `README` claims Windows 10/11 support equal to macOS.
- **SYS:** SYS-006, SYS-011, SYS-017. **FEAT:** FEAT-007, FEAT-012, FEAT-030.
- **Evidence:** OBSERVED. **Counterevidence:** Windows GUI apps usually inherit the user PATH (INFERRED), so augmentation may be unnecessary. **Confidence:** Medium.
- **Disposition:** DOCUMENT (supported platforms; Linux status) and INVESTIGATE Windows installs (e.g., npm global dir, Scoop).
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-026 — Manual service delete without confirm/undo; silent unknown-id upsert
- **Category:** 11 Operational liability (user data).
- **Description:** The trash button in `ManualServicesTab` calls `onDelete` immediately. Recovery requires a prior export or manually restoring `manual_services.json.bak` (one generation). `upsert_manual_service` with an `id` that no longer exists returns success without saving (`saved_svc = None`).
- **SYS:** SYS-014, SYS-002. **FEAT:** FEAT-017.
- **Evidence:** OBSERVED. **Counterevidence:** `.bak` exists; data is user-re-enterable. **Confidence:** High.
- **Disposition:** REFACTOR (undo toast or confirm; return error for unknown id).
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-027 — Stale Claude telemetry presented as live
- **Category:** 11 Operational liability (data freshness).
- **Description:** `fetch_claude` reads the telemetry file on every poll regardless of age. If Claude Code has not run for days but `resets_at` is still in the future (weekly window), the last `used_percentage` is shown as "LIVE QUOTA" with description "Live via statusline · HH:MM" (time only, no date). Actual usage from other devices/sessions is not reflected until the next local prompt.
- **SYS:** SYS-009. **FEAT:** FEAT-004.
- **Evidence:** OBSERVED (`updated_at` used only for the label). **Counterevidence:** Expired windows are handled (`expired` → `RESET READY`). **Confidence:** Medium.
- **Disposition:** REFACTOR (age-aware badge/label; include date when not today).
- **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-028 — No release/signing/update pipeline; floating toolchain
- **Category:** 11 Operational liability (secondary: 12 Stranded investment).
- **Description:** No git tags, no release workflow, no code signing/notarization, no updater plugin; CI builds `--no-bundle` and discards artifacts. Rust toolchain floats (`dtolnay/rust-toolchain@stable`, no `rust-toolchain.toml`). Users must build from source (README Quick Start). Operational status of every feature is therefore UNKNOWN.
- **SYS:** SYS-017. **FEAT:** FEAT-030 (and all).
- **Evidence:** OBSERVED absence. **Counterevidence:** May be intentional for a personal tool. **Confidence:** High.
- **Value view:** Substantial UI/UX investment reaches only users able to build from source.
- **Disposition:** INVESTIGATE (decide distribution intent before building a pipeline).
- **Effort:** M. **Priority:** P4. **Status:** OPEN.

### EXT-029 — Code-comment drift
- **Category:** 9 Documentation debt.
- **Description:** `models.rs` comment on `AppSettings.theme` lists `"obsidian" | "midnight" | "light" | "system"` (omits `glass`). `Sparkline.tsx` comment says "capped at 6h horizon" but code caps at 8 h. `storage.rs` constant doc says 7-day retention while cap yields less (EXT-013). `tauri.conf.json`/`ci.yml` fine.
- **SYS:** SYS-010, SYS-013. **FEAT:** FEAT-013, FEAT-021.
- **Evidence:** OBSERVED. **Confidence:** High.
- **Disposition:** DOCUMENT. **Effort:** S. **Priority:** P3. **Status:** OPEN.

### EXT-030 — Manual-service editor closes after a failed save
- **Category:** 11 Operational liability (inconsistent error handling; same class as EXT-001).
- **Description:** `ManualServicesTab.handleSave` awaits `onUpsert(...)` and then always calls `setDrawerOpen(false)`. When the backend rejects (e.g. `Service name cannot be empty.`, disk error), the error toast appears but the drawer closes and the user's typed form input is discarded, which reads as success. Since Phase 1 `onUpsert` resolves `false` on failure, so the fix is a one-line guard.
- **Paths/symbols:** `src/components/ManualServicesTab.tsx::handleSave`; `src/App.tsx::handleUpsertManual`; `lib.rs::upsert_manual_service`.
- **SYS:** SYS-014, SYS-002. **FEAT:** FEAT-017.
- **Evidence:** OBSERVED by code trace during Phase 1. Not reproduced at runtime.
- **Counterevidence:** The error toast is shown; the frontend already blocks empty names, so the most common backend rejection is pre-empted.
- **Confidence:** High.
- **Current contribution:** Closes the drawer after a successful save.
- **Maintenance burden:** Low.
- **Operational consequences:** Lost form input after a rare backend failure.
- **Resource waste:** None.
- **Risk if unchanged:** Low. **Risk of modification:** Low. **Risk of removal:** N/A.
- **Disposition:** REFACTOR (close the drawer only when `onUpsert` resolves `true`).
- **Required verification:** Component test with a rejecting `upsert_manual_service` asserting the drawer stays open with its input.
- **Effort:** S. **Priority:** P3. **Status:** REMEDIATED (Phase 1, 2027-01-02; commit `5bfe33f` on branch `phase-1-feedback-settings-integrity`).
- **Resolution:** `handleSave` closes the drawer only when `onUpsert` resolves `true`. Verified by two tests in `src/App.settings.test.tsx` (failed save keeps the drawer and typed name, which failed before the fix; successful save closes it).

---

## C2. Dead Code Investigation Protocol — applied

Indirect-consumer checks performed for EXT-020/021 candidates:

| Mechanism | Applicable? | Result |
| :--- | :--- | :--- |
| Dynamic imports / runtime registration | TS: no `import()` found; Rust: `generate_handler!` lists all 19 commands (18 at baseline + `patch_settings` from Phase 1) | No hidden consumers |
| Tauri commands (external API consumers) | 18 of 19 invoked from `api.ts`. `update_settings` has had no bundled caller since Phase 1 and is kept for compatibility | `update_settings` is a future removal candidate (re-run this protocol first) |
| Conditional compilation | `cfg(target_os)` in `lib.rs`, `sound.rs`, `providers/*`; `cfg(test)` helper `append_snapshot_history` | Platform code treated as conditionally used, not dead |
| Feature flags | URL flag `?demo=1` (FEAT-027) | Conditionally used |
| Serialization requirements | All `models.rs` fields serialized over IPC or storage; `AgyCommand`/`RpcResponse` fields needed for serde | Retain |
| Migrations / compatibility | `migrate_legacy_dir_if_needed` | Intentionally dormant (EXT-021) |
| Build scripts / tooling | `scripts/*.mjs` consume `dist/`, write `docs/assets`, `src-tauri/icons` | Conditionally used |
| Public library interfaces | Crate is an app (`ai_arsenal_lib` consumed only by `main.rs`) | No external consumers INFERRED |
| Dynamic CSS class construction | `is-${tone}` → `is-amber/cyan/emerald/muted` | Excluded from orphan list |
| External links to assets | Cannot be checked offline | UNKNOWN |

**To establish removal safety** for any EXT-020 item: (1) branch removal, (2) `npx tsc --noEmit`, `npx vitest run`, `cargo test --lib`, `cargo clippy`, (3) `npm run build` + `tauri build` on macOS and Windows, (4) manual visual pass of all tabs × 5 themes, (5) for assets, search external references.

---

## C4–C5. Dispositions & Lifecycle

Disposition vocabulary: RETAIN · DOCUMENT · INVESTIGATE · MEASURE · COMPLETE INTEGRATION · CONSOLIDATE · REFACTOR · ISOLATE · DEPRECATE · REMOVE CANDIDATE · MONITOR.

Lifecycle: OPEN → INVESTIGATING → ACCEPTED / DEFERRED / REJECTED → REMEDIATED → VERIFIED CLOSED (or SUPERSEDED). When closing, append: commit SHA, verification performed, and date. Never delete an entry; never reuse an id.

---

## C6. Value Engineering Analysis (significant findings)

| EXT | Function provided | Beneficiary | If removed | If unchanged | Simpler alternative | Evidence needed | Reversibility |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| 001 | Success feedback | User | No confirmations | Misleading feedback persists | Handlers return `boolean`; flash only on success | Component test | Fully reversible |
| 002 | One settings command | Dev simplicity | — | Rare lost toggles | `patch_settings(partial)` | Concurrency test | Reversible (additive command) |
| 003 | Visual health cues | User | — | Cues disagree with alerts | Thresholds in payload | Product decision | Reversible |
| 005 | Provider-tailored labels | User | Generic labels | 8 edits per new provider | Metadata on snapshot | Fake-provider test | Reversible |
| 006 | Typed IPC | Dev | — | Drift risk on every DTO change | Codegen / contract test | CI contract test | Reversible |
| 008 | Quiet resilience | User | — | Undiagnosable failures | Rotating file log | Fault injection | Additive |
| 016 | Exact Claude quota | Claude users with loader | Lose FEAT-004 value | Confusing "armed" state | Freshness detection + docs | Test w/ and w/o loader | Reversible |
| 019 | Demo/capture | Maintainer | Breaks FEAT-028 | Small bundle residue | Build-time flag | Bundle diff | Reversible |
| 020 | None / minimal | — | Nothing lost (verify) | Minor clutter | Delete | C2 steps | Git-reversible |
| 021 | Legacy data carry-over | Hypothetical pre-repo users | Those users lose data | Negligible cost | Keep | Maintainer confirmation | Git-reversible, data-irreversible |
| 022 | — | Future maintainers | — | Regressions undetected | Targeted tests | — | Additive |
| 024 | Working commands | — | — | Fixes replicated in 4–5 places | Extract helpers | Tests first | Reversible |

**Complexity classification:**
- *Essential:* storage crash-safety (I-1, I-4, I-5), reminder scheduling with jitter tolerance, Codex persistent RPC, JSONL incremental dedup.
- *Accidental:* EXT-003, 004, 005, 006, 023, 024.
- *Intentional redundancy:* Rust + TS reset-clock formatting for different surfaces; `.bak` files.
- *Unnecessary redundancy:* EXT-023 burn-rate threshold copies; EXT-010 JS packages.
- *Historical compatibility:* EXT-021.
- *Experimental investment:* EXT-019 demo mode (recoverable, valuable for tooling).
- *Recoverable investment:* EXT-016 bridge (complete integration), EXT-028 (distribution).
- *Genuine waste (candidate):* EXT-020 items.
- *Unknown value:* EXT-015 restart re-alerting (intent undocumented).

---

## C7. Prioritization detail (independent dimensions)

| EXT | Severity | Confidence | Exposure | Frequency | Effort | Reversibility | Expected benefit |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| 001 | Medium | High | All Settings users | Every failed action | S | High | High |
| 002 | Low–Med | Medium | Users mixing tray + UI | Rare | M | High | Medium |
| 003 | Medium | High | Users changing thresholds | Continuous | M | High | Medium |
| 005 | Low (today) | High | Maintainers | Per new provider | M | High | Medium |
| 006 | Medium (latent) | High | Maintainers | Per DTO change | M | High | Medium |
| 008 | Medium | High | All users (in failure) | On failure | M | High | High |
| 016 | Medium | High | Claude users | Continuous once enabled | M | High | High |
| 022 | Medium | High | Maintainers | Every change | M–L | High | High |
| 014 | Low | Medium | Users who clear history | Rare | S | High | Low |
| 018 | Low–Med | Medium | All users | Each slow poll | S/M | High | Medium (if measured) |

Priority never implies permission to modify code.

---

## C8. Reconciliation Roadmap

Phases are recommendations only; none has been started.

### Phase 1 — Feedback & settings-write integrity (test-first) ← **recommended next**
- **Objective:** Users never see success after failure; settings writes never revert concurrent changes.
- **EXT:** 001, 002 (+ tests from 022).
- **Dependencies:** None.
- **Expected value:** Removes the only P1; protects every future setting.
- **Risks:** IPC contract change for settings (keep old command during transition).
- **Acceptance criteria:** (a) failing IPC in each SettingsTab action leaves an error toast and no success toast; (b) two interleaved partial updates both persist; (c) tray toggle during UI edit survives.
- **Verification:** New Vitest component tests with mocked `invoke`; Rust concurrency test; manual hotkey-conflict check on macOS + Windows.
- **Rollback:** Revert commit; settings file format unchanged.
- **Outcome (2027-01-02, commit `5bfe33f` on branch `phase-1-feedback-settings-integrity`):** acceptance (a), (b) and (c) are met by automated tests (`src/App.settings.test.tsx`, 15 tests including 2 for EXT-030; 5 new Rust `merge_settings_patch` tests). Added dev dependency `jsdom@31.3.0` for component tests. Still open: manual hotkey-conflict check on macOS + Windows, and a true concurrent Rust test through `AppState` (moved to Phase 2). New finding EXT-030 recorded and fixed in the same commit.

### Phase 2 — Verification & regression protection
- **Objective:** Cover untested critical paths before refactors.
- **EXT:** 022, 014, 015, 012 (tests only).
- **Dependencies:** Phase 1 test harness.
- **Acceptance:** tests for `apply_snapshots` alert loop, `find_tray_metric`, Antigravity mapping (extract pure fn), `import_backup_json` rollback, clear-vs-poll interleaving; CI adds `cargo clippy -D warnings` and a TS lint step.
- **Rollback:** Tests are additive.

### Phase 3 — Policy & contract consolidation
- **Objective:** One source for thresholds, window classification, provider metadata, DTO types.
- **EXT:** 003, 004, 005, 006, 007, 023.
- **Dependencies:** Phase 2 (snapshot tests of UI bands).
- **Expected value:** New provider/threshold changes become single-site.
- **Risks:** Visual changes users notice; requires a product decision on heuristic thresholds (Advisor).
- **Acceptance:** No hardcoded health constants in components; payload carries provider metadata; contract test passes.
- **Rollback:** Per-commit revert; payload fields additive.

### Phase 4 — Observability & operational hardening
- **Objective:** Diagnose field failures; make the bridge honest.
- **EXT:** 008, 016, 027, 017, 025, 026.
- **Acceptance:** rotating log in app data; watcher/notification health surfaced; bridge shows "no telemetry received since …"; no overwrite of user-modified bridge file; delete has undo.
- **Verification:** fault-injection tests; manual with/without `statusline-toolkit`.
- **Rollback:** Additive; logging can be disabled.

### Phase 5 — Documentation reconciliation
- **EXT:** 009, 029, 021 (document intent), 025 (platform matrix).
- **Acceptance:** every numeric README claim is measured with method stated or removed.

### Phase 6 — Safe removal & isolation
- **EXT:** 010, 020, 019 (isolate), 011 (CSP).
- **Dependencies:** Phases 2 and 5.
- **Acceptance:** C2 removal-safety steps pass on macOS + Windows.
- **Rollback:** Git revert.

### Phase 7 — Measurement & optimization
- **EXT:** 013, 018, 017(d).
- **Acceptance:** recorded measurements (history size, fsync latency, provider latency, Codex RSS) before any change; changes only where measurements justify.

### Phase 8 — Boundary restoration
- **EXT:** 024, 012 (id namespacing + history migration).
- **Dependencies:** Phases 2–3.
- **Risks:** history id migration; broad diff.
- **Rollback:** keep migration reversible (write old ids to `.bak`).

### Phase 9 — Distribution & continuous drift prevention
- **EXT:** 028; maintenance contracts in all three documents.
- **Acceptance:** decision recorded on distribution; if yes, signed build pipeline; CI checks that FEAT/SYS/EXT ids referenced in docs exist.

---

## Registry Maintenance Contract

- Allocate the next unused `EXT-NNN` (current max `EXT-030`); never renumber or reuse.
- A new finding must include every field in the C3 template, or mark a field UNKNOWN explicitly.
- Changing status requires evidence: PR/commit link for REMEDIATED; test or measurement reference for VERIFIED CLOSED.
- When a finding affects a feature or subsystem, update the back-reference in [FEATURES.md](FEATURES.md) / [ARCHITECTURE.md](ARCHITECTURE.md) in the same change.
- Re-run the C2 protocol before acting on any REMOVE CANDIDATE.
