import React, { useEffect, useRef, useState } from "react";
import {
  Bell,
  BellRing,
  CheckCircle2,
  Copy,
  Download,
  KeyRound,
  Keyboard,
  Link2,
  Palette,
  Power,
  RefreshCw,
  ShieldAlert,
  Sliders,
  Terminal,
  Trash2,
  Upload,
  Volume2,
  XCircle,
} from "lucide-react";
import type {
  AppSettings,
  CliDiagnostic,
  NotificationSoundStyle,
  ThemeMode,
} from "../types";
import { setBlurHideSuppressed } from "../api";
import { isMacOS } from "../utils/platform";
import { ArsenalSlidebar } from "./ArsenalSlidebar";

type SettingsSection = "general" | "alerts" | "providers";

interface SettingsTabProps {
  settings: AppSettings;
  autostartEnabled: boolean;
  claudeBridgeInstalled: boolean;
  cliDiagnostics: CliDiagnostic[];
  rescanning: boolean;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
  onPreviewTheme?: (theme: ThemeMode | null) => void;
  onToggleAutostart: (enabled: boolean) => Promise<void>;
  onToggleClaudeBridge: (enabled: boolean) => Promise<void>;
  onRescanClis: () => Promise<void>;
  onPlayTestSound: (options?: {
    style?: NotificationSoundStyle;
    volume?: number;
    cue?: "test" | "reset" | "urgent" | "warn" | "critical";
  }) => Promise<void>;
  onSendTestAlert: (kind?: "default" | "reset") => Promise<void>;
  onSaveBackupFile: () => Promise<string | null>;
  onCopyBackupJson: () => Promise<string | null>;
  onImportBackup: (jsonText: string) => Promise<boolean>;
  onNotify: (msg: string) => void;
  onClearHistory: () => Promise<void>;
  onQuit: () => Promise<void>;
}

const WINDOWS_SHORTCUTS: { label: string; value: string | null }[] = [
  { label: "Ctrl+Shift+A", value: "Ctrl+Shift+A" },
  { label: "Alt+Shift+A", value: "Alt+Shift+A" },
  { label: "Ctrl+Alt+A", value: "Ctrl+Alt+A" },
  { label: "Off", value: null },
];

const MAC_SHORTCUTS: { label: string; value: string | null }[] = [
  { label: "⌃⇧A", value: "Ctrl+Shift+A" },
  { label: "⌥⇧A", value: "Alt+Shift+A" },
  { label: "⌃⌥A", value: "Ctrl+Alt+A" },
  { label: "Off", value: null },
];

const THEMES: { id: ThemeMode; label: string; swatches: [string, string] }[] = [
  { id: "obsidian", label: "Obsidian", swatches: ["#0d121d", "#10b981"] },
  { id: "midnight", label: "Midnight", swatches: ["#0f1733", "#6366f1"] },
  { id: "glass", label: "Glass", swatches: ["#13223b", "#38bdf8"] },
  { id: "cyber", label: "Cyber", swatches: ["#150826", "#ec4899"] },
  { id: "light", label: "Light", swatches: ["#f5f7fc", "#0ea5e9"] },
  { id: "system", label: "System", swatches: ["#1e293b", "#e2e8f0"] },
];

const SOUND_STYLES: { id: NotificationSoundStyle; label: string }[] = [
  { id: "chime", label: "Chime" },
  { id: "ping", label: "Ping" },
  { id: "radar", label: "Radar" },
  { id: "system", label: "System" },
];

const MIN_UNUSED_OPTIONS = [1, 5, 10, 25];
const VIZ_BARS = [0, 1, 2, 3, 4, 5, 6];

export const SettingsTab: React.FC<SettingsTabProps> = ({
  settings,
  autostartEnabled,
  claudeBridgeInstalled,
  cliDiagnostics,
  rescanning,
  onUpdateSettings,
  onPreviewTheme,
  onToggleAutostart,
  onToggleClaudeBridge,
  onRescanClis,
  onPlayTestSound,
  onSendTestAlert,
  onSaveBackupFile,
  onCopyBackupJson,
  onImportBackup,
  onNotify,
  onClearHistory,
  onQuit,
}) => {
  const fileInputRef = useRef<HTMLInputElement>(null);
  const vizTimerRef = useRef<number | null>(null);
  const isMac = isMacOS();
  const shortcuts = isMac ? MAC_SHORTCUTS : WINDOWS_SHORTCUTS;

  const [section, setSection] = useState<SettingsSection>("general");
  const [soundPlaying, setSoundPlaying] = useState(false);
  const [agyPathDraft, setAgyPathDraft] = useState(
    settings.agyPathOverride ?? "",
  );
  const [codexPathDraft, setCodexPathDraft] = useState(
    settings.codexPathOverride ?? "",
  );
  const [deepseekKeyDraft, setDeepseekKeyDraft] = useState(
    settings.deepseekApiKey ?? "",
  );
  const [openrouterKeyDraft, setOpenrouterKeyDraft] = useState(
    settings.openrouterApiKey ?? "",
  );
  const [warnDraft, setWarnDraft] = useState(settings.warnThresholdPct);
  const [critDraft, setCritDraft] = useState(settings.criticalThresholdPct);
  const [volumeDraft, setVolumeDraft] = useState(
    settings.notificationSoundVolume ?? 75,
  );

  useEffect(() => {
    setWarnDraft(settings.warnThresholdPct);
    setCritDraft(settings.criticalThresholdPct);
  }, [settings.warnThresholdPct, settings.criticalThresholdPct]);

  useEffect(() => {
    setVolumeDraft(settings.notificationSoundVolume ?? 75);
  }, [settings.notificationSoundVolume]);

  useEffect(() => {
    setAgyPathDraft(settings.agyPathOverride ?? "");
    setCodexPathDraft(settings.codexPathOverride ?? "");
    setDeepseekKeyDraft(settings.deepseekApiKey ?? "");
    setOpenrouterKeyDraft(settings.openrouterApiKey ?? "");
  }, [
    settings.agyPathOverride,
    settings.codexPathOverride,
    settings.deepseekApiKey,
    settings.openrouterApiKey,
  ]);

  useEffect(() => {
    return () => {
      if (vizTimerRef.current !== null) {
        window.clearTimeout(vizTimerRef.current);
      }
    };
  }, []);

  const flash = (msg: string) => onNotify(msg);

  const patch = async (partial: Partial<AppSettings>) => {
    await onUpdateSettings({ ...settings, ...partial });
  };

  const triggerSoundPreview = async (options?: {
    style?: NotificationSoundStyle;
    volume?: number;
    cue?: "test" | "reset" | "urgent" | "warn" | "critical";
  }) => {
    setSoundPlaying(true);
    if (vizTimerRef.current !== null) {
      window.clearTimeout(vizTimerRef.current);
    }
    vizTimerRef.current = window.setTimeout(() => {
      vizTimerRef.current = null;
      setSoundPlaying(false);
    }, 820);
    await onPlayTestSound(options);
  };

  const detectedCount = cliDiagnostics.filter((d) => d.found).length;
  const subIdx = section === "general" ? 0 : section === "alerts" ? 1 : 2;

  return (
    <div className="tab-stack">
      <div
        className="settings-subnav"
        role="tablist"
        aria-label="Settings categories"
        style={{ "--active-sub-idx": subIdx } as React.CSSProperties}
      >
        <span className="settings-subnav-glider" aria-hidden="true" />
        <button
          type="button"
          role="tab"
          aria-selected={section === "general"}
          className={`settings-subtab ${section === "general" ? "is-active" : ""}`}
          onClick={() => setSection("general")}
        >
          <Sliders size={11} />
          <span>General</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={section === "alerts"}
          className={`settings-subtab ${section === "alerts" ? "is-active" : ""}`}
          onClick={() => setSection("alerts")}
        >
          <Bell size={11} />
          <span>Alerts &amp; Sound</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={section === "providers"}
          className={`settings-subtab ${section === "providers" ? "is-active" : ""}`}
          onClick={() => setSection("providers")}
        >
          <Terminal size={11} />
          <span>CLIs &amp; Data</span>
          {cliDiagnostics.length > 0 && (
            <span className="subtab-dot-count">
              {detectedCount}/{cliDiagnostics.length}
            </span>
          )}
        </button>
      </div>

      {section === "general" && (
        <>
          <section className="settings-card">
            <div className="settings-card-head">
              <Palette size={13} />
              <h3>Appearance</h3>
            </div>

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>Theme Skin</strong>
                <span className="mono-accent is-emerald">Hover to preview</span>
              </div>
              <div
                className="theme-swatch-grid"
                onMouseLeave={() => onPreviewTheme?.(null)}
              >
                {THEMES.map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    className={`theme-skin-btn ${settings.theme === t.id ? "is-active" : ""}`}
                    onMouseEnter={() => onPreviewTheme?.(t.id)}
                    onFocus={() => onPreviewTheme?.(t.id)}
                    onBlur={() => onPreviewTheme?.(null)}
                    onClick={() => {
                      onPreviewTheme?.(null);
                      patch({ theme: t.id });
                    }}
                  >
                    <span
                      className="theme-skin-preview"
                      style={{
                        background: `linear-gradient(135deg, ${t.swatches[0]} 55%, ${t.swatches[1]} 100%)`,
                      }}
                    />
                    <span>{t.label}</span>
                  </button>
                ))}
              </div>
            </div>

            {!isMac && (
              <div className="setting-row">
                <div>
                  <strong>Windows 11 DWM Acrylic</strong>
                  <span>Native translucent backdrop on Glass &amp; Cyber themes</span>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={settings.windowsAcrylic ?? false}
                  className={`toggle-switch ${settings.windowsAcrylic ? "is-on" : ""}`}
                  onClick={() =>
                    patch({ windowsAcrylic: !(settings.windowsAcrylic ?? false) })
                  }
                >
                  <span className="toggle-knob" />
                </button>
              </div>
            )}
          </section>

          <section className="settings-card">
            <div className="settings-card-head">
              <Sliders size={13} />
              <h3>{isMac ? "Menu Bar & Behavior" : "Tray & Behavior"}</h3>
            </div>

            <div className="setting-row">
              <div>
                <strong>
                  {isMac ? "Start at Login" : "Start with Windows"}
                </strong>
                <span>
                  {isMac
                    ? "Launch hidden in menu bar on sign-in"
                    : "Launch minimized in system tray on sign-in"}
                </span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={autostartEnabled}
                className={`toggle-switch ${autostartEnabled ? "is-on" : ""}`}
                onClick={async () => {
                  await onToggleAutostart(!autostartEnabled);
                  flash(
                    !autostartEnabled ? "Auto-start enabled" : "Auto-start off",
                  );
                }}
              >
                <span className="toggle-knob" />
              </button>
            </div>

            <div className="setting-row">
              <div>
                <strong>Pin Flyout Window</strong>
                <span>Keep open when clicking outside</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={settings.pinWindow}
                className={`toggle-switch ${settings.pinWindow ? "is-on" : ""}`}
                onClick={() => patch({ pinWindow: !settings.pinWindow })}
              >
                <span className="toggle-knob" />
              </button>
            </div>

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>
                  {isMac ? "Menu Bar Icon Metric" : "Tray Icon Badge Metric"}
                </strong>
              </div>
              <select
                className="settings-select"
                value={settings.trayMetric}
                onChange={(e) => patch({ trayMetric: e.target.value })}
              >
                <option value="lowest_all">
                  Lowest Across All Live Providers (Auto)
                </option>
                <option value="lowest_antigravity">
                  Antigravity — Lowest Bucket
                </option>
                <option value="gemini-5h">Antigravity — Gemini 5-Hour</option>
                <option value="gemini-weekly">
                  Antigravity — Gemini Weekly
                </option>
                <option value="3p-5h">Antigravity — Partner 5-Hour</option>
                <option value="lowest_codex">
                  OpenAI Codex — Lowest Bucket
                </option>
                <option value="codex-5h">OpenAI Codex — 5-Hour Limit</option>
                <option value="codex-weekly">
                  OpenAI Codex — Weekly Limit
                </option>
                <option value="lowest_claude">
                  Claude Code — Lowest Bucket
                </option>
                <option value="claude-5h">Claude Code — 5-Hour Limit</option>
                <option value="claude-weekly">
                  Claude Code — Weekly Limit
                </option>
                <option value="deepseek-balance">
                  DeepSeek API — Live Balance
                </option>
                <option value="openrouter-balance">
                  OpenRouter — Live Balance
                </option>
              </select>
            </div>

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>Refresh Interval</strong>
              </div>
              <div className="segmented-pills">
                {[
                  { label: "30s", val: 30 },
                  { label: "1m", val: 60 },
                  { label: "2m", val: 120 },
                  { label: "5m", val: 300 },
                  { label: "10m", val: 600 },
                ].map((opt) => (
                  <button
                    key={opt.val}
                    type="button"
                    className={`seg-pill ${settings.pollIntervalSecs === opt.val ? "is-active" : ""}`}
                    onClick={() => patch({ pollIntervalSecs: opt.val })}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>
                  <Keyboard
                    size={11}
                    style={{ verticalAlign: "-1px", marginRight: 5 }}
                  />
                  Global Toggle Hotkey
                </strong>
              </div>
              <div className="segmented-pills is-four">
                {shortcuts.map((opt) => (
                  <button
                    key={opt.label}
                    type="button"
                    className={`seg-pill ${(settings.globalShortcut ?? null) === opt.value ? "is-active" : ""}`}
                    onClick={async () => {
                      await patch({ globalShortcut: opt.value });
                      flash(
                        opt.value
                          ? `Hotkey set to ${opt.label}`
                          : "Global hotkey disabled",
                      );
                    }}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>
          </section>

          <section className="settings-card">
            <div className="danger-actions">
              <button
                type="button"
                className="secondary-btn"
                onClick={() => setSection("providers")}
              >
                <Download size={13} />
                <span>Backups &amp; CLIs</span>
              </button>
              <button type="button" className="danger-btn" onClick={onQuit}>
                <Power size={13} />
                <span>Quit App</span>
              </button>
            </div>
          </section>
        </>
      )}

      {section === "alerts" && (
        <section className="settings-card">
          <div className="settings-card-head">
            <Bell size={13} />
            <h3>Notifications &amp; Sound Studio</h3>
            <div
              className={`sound-viz ${soundPlaying ? "is-playing" : ""}`}
              aria-hidden="true"
            >
              {VIZ_BARS.map((i) => (
                <span
                  key={i}
                  className="sound-viz-bar"
                  style={{ animationDelay: `${i * 55}ms` }}
                />
              ))}
            </div>
          </div>

          <div className="setting-row">
            <div>
              <strong>
                {isMac
                  ? "Enable macOS Notifications"
                  : "Enable Windows Notifications"}
              </strong>
              <span>Desktop alerts for low quota &amp; reset reminders</span>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={settings.notificationsEnabled}
              className={`toggle-switch ${settings.notificationsEnabled ? "is-on" : ""}`}
              onClick={() =>
                patch({ notificationsEnabled: !settings.notificationsEnabled })
              }
            >
              <span className="toggle-knob" />
            </button>
          </div>

          {!settings.notificationsEnabled && (
            <div className="notif-paused-hint">
              Desktop notifications are off. Alert badges and scheduled reset
              reminders are paused until re-enabled.
            </div>
          )}

          <div className="setting-row">
            <div>
              <strong>Notification Sound</strong>
              <span>Play audible tone with alerts (works when hidden)</span>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={settings.notificationSoundEnabled}
              className={`toggle-switch ${settings.notificationSoundEnabled ? "is-on" : ""}`}
              onClick={async () => {
                const nextOn = !settings.notificationSoundEnabled;
                await patch({ notificationSoundEnabled: nextOn });
                if (nextOn) {
                  await triggerSoundPreview({
                    style: settings.notificationSoundStyle,
                    volume: volumeDraft,
                    cue: "test",
                  });
                }
              }}
            >
              <span className="toggle-knob" />
            </button>
          </div>

          {settings.notificationSoundEnabled && (
            <>
              <div className="setting-row is-stacked">
                <div className="setting-label-row">
                  <strong>Sound Style</strong>
                  <span className="mono-accent is-emerald">
                    {settings.notificationSoundStyle}
                  </span>
                </div>
                <div className="segmented-pills is-four">
                  {SOUND_STYLES.map((st) => (
                    <button
                      key={st.id}
                      type="button"
                      className={`seg-pill ${settings.notificationSoundStyle === st.id ? "is-active" : ""}`}
                      onClick={async () => {
                        await patch({ notificationSoundStyle: st.id });
                        await triggerSoundPreview({
                          style: st.id,
                          volume: volumeDraft,
                          cue: "reset",
                        });
                      }}
                    >
                      {st.label}
                    </button>
                  ))}
                </div>
              </div>

              {(isMac || settings.notificationSoundStyle !== "system") && (
                <div className="setting-row is-stacked">
                  <div className="setting-label-row">
                    <strong>Sound Volume</strong>
                    <span className="mono-accent is-emerald">
                      {volumeDraft}%
                    </span>
                  </div>
                  <ArsenalSlidebar
                    value={volumeDraft}
                    min={10}
                    max={100}
                    unit="percent"
                    accentColor="#10b981"
                    compact
                    hideSteppers
                    disableHealthColors
                    onChange={(v) => setVolumeDraft(Math.max(10, Math.round(v)))}
                    onCommit={async (v) => {
                      const nextVol = Math.max(10, Math.round(v));
                      await patch({ notificationSoundVolume: nextVol });
                      await triggerSoundPreview({
                        style: settings.notificationSoundStyle,
                        volume: nextVol,
                        cue: "test",
                      });
                    }}
                  />
                </div>
              )}
            </>
          )}

          <div className="setting-divider" />

          <div className="setting-row">
            <div>
              <strong>Unused Quota &amp; Credit Reset Reminders</strong>
              <span>
                Notify 1 day before, 12h before, &amp; hourly in the final 12h
                for coding agents and AI Credit Vault tools (Flow, Higgsfield, etc.)
              </span>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={settings.resetRemindersEnabled}
              className={`toggle-switch ${settings.resetRemindersEnabled ? "is-on" : ""}`}
              onClick={() =>
                patch({
                  resetRemindersEnabled: !settings.resetRemindersEnabled,
                })
              }
            >
              <span className="toggle-knob" />
            </button>
          </div>

          {settings.resetRemindersEnabled && (
            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>Minimum Unused Quota to Remind</strong>
                <span className="mono-accent is-amber">
                  &ge; {settings.resetReminderMinRemainingPct}% left
                </span>
              </div>
              <div className="segmented-pills is-four">
                {MIN_UNUSED_OPTIONS.map((pct) => (
                  <button
                    key={pct}
                    type="button"
                    className={`seg-pill ${settings.resetReminderMinRemainingPct === pct ? "is-active" : ""}`}
                    onClick={() =>
                      patch({ resetReminderMinRemainingPct: pct })
                    }
                  >
                    {pct}%+
                  </button>
                ))}
              </div>
            </div>
          )}

          <div className="setting-divider" />

          <div className="setting-row is-stacked">
            <div className="setting-label-row">
              <strong>Warning Alert Threshold</strong>
              <span className="mono-accent is-amber">
                {warnDraft}% remaining
              </span>
            </div>
            <ArsenalSlidebar
              value={warnDraft}
              min={5}
              max={90}
              unit="percent"
              accentColor="#f59e0b"
              compact
              hideSteppers
              disableHealthColors
              onChange={(v) => {
                const nextWarn = Math.max(5, Math.round(v));
                setWarnDraft(nextWarn);
                if (critDraft > nextWarn) setCritDraft(nextWarn);
              }}
              onCommit={(v) => {
                const nextWarn = Math.max(5, Math.round(v));
                patch({
                  warnThresholdPct: nextWarn,
                  criticalThresholdPct: Math.min(critDraft, nextWarn),
                });
              }}
            />
          </div>

          <div className="setting-row is-stacked">
            <div className="setting-label-row">
              <strong>Critical Alert Threshold</strong>
              <span className="mono-accent is-red">{critDraft}% remaining</span>
            </div>
            <ArsenalSlidebar
              value={critDraft}
              min={1}
              max={Math.max(5, warnDraft)}
              unit="percent"
              accentColor="#ef4444"
              compact
              hideSteppers
              disableHealthColors
              onChange={(v) => setCritDraft(Math.max(1, Math.round(v)))}
              onCommit={(v) =>
                patch({ criticalThresholdPct: Math.max(1, Math.round(v)) })
              }
            />
          </div>

          <div className="notif-test-grid">
            <button
              type="button"
              className="secondary-btn"
              onClick={async () => {
                await triggerSoundPreview({
                  style: settings.notificationSoundStyle,
                  volume: volumeDraft,
                  cue: "reset",
                });
                flash("Played sound preview");
              }}
              title="Preview the selected notification sound"
            >
              <Volume2 size={13} />
              <span>Test Sound</span>
            </button>

            <button
              type="button"
              className="secondary-btn"
              onClick={async () => {
                await onSendTestAlert("reset");
                flash(
                  isMac
                    ? "Reset preview sent (check System Settings → Notifications if hidden)"
                    : "Reset reminder preview sent",
                );
              }}
              title="Preview the 12h/hourly unused-quota reset notification"
            >
              <BellRing size={13} />
              <span>Reset Alert</span>
            </button>

            <button
              type="button"
              className="secondary-btn"
              onClick={async () => {
                await onSendTestAlert("default");
                flash(
                  isMac
                    ? "Test alert sent (check System Settings → Notifications if hidden)"
                    : "Test notification sent",
                );
              }}
              title="Send a standard test desktop notification"
            >
              <ShieldAlert size={13} />
              <span>Test Alert</span>
            </button>
          </div>
        </section>
      )}

      {section === "providers" && (
        <>
          <section className="settings-card">
            <div className="settings-card-head">
              <Terminal size={13} />
              <h3>Live CLI Detection</h3>
              <button
                type="button"
                className="head-inline-btn"
                onClick={async () => {
                  await onRescanClis();
                  flash("Re-scanned local AI CLIs");
                }}
                disabled={rescanning}
                title="Clear CLI cache and re-scan PATH / Homebrew / ~/.local/bin"
              >
                <RefreshCw size={11} className={rescanning ? "spin" : ""} />
                <span>Re-scan</span>
              </button>
            </div>

            <div className="cli-diag-list">
              {cliDiagnostics.map((d) => (
                <div
                  key={d.id}
                  className={`cli-diag-row ${d.found ? "is-found" : "is-missing"}`}
                >
                  <span className="cli-diag-icon">
                    {d.found ? (
                      <CheckCircle2 size={13} />
                    ) : (
                      <XCircle size={13} />
                    )}
                  </span>
                  <div className="cli-diag-text">
                    <strong>{d.label}</strong>
                    <span title={d.resolvedPath ?? "Not detected"}>
                      {d.found && d.resolvedPath
                        ? d.resolvedPath
                        : "Not detected — install or set custom path below"}
                    </span>
                  </div>
                </div>
              ))}
            </div>

            <div className="setting-divider" />

            <div className="setting-row">
              <div>
                <strong>
                  <Link2
                    size={11}
                    style={{ verticalAlign: "-1px", marginRight: 5 }}
                  />
                  Claude Statusline Bridge
                </strong>
                <span>
                  Captures live 5h &amp; 7d quota via ~/.claude/statusline-plugins
                </span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={claudeBridgeInstalled}
                className={`toggle-switch ${claudeBridgeInstalled ? "is-on" : ""}`}
                onClick={async () => {
                  await onToggleClaudeBridge(!claudeBridgeInstalled);
                  flash(
                    !claudeBridgeInstalled
                      ? "Claude statusline bridge installed"
                      : "Claude statusline bridge removed",
                  );
                }}
              >
                <span className="toggle-knob" />
              </button>
            </div>
          </section>

          <section className="settings-card">
            <div className="settings-card-head">
              <KeyRound size={13} />
              <h3>Live API Balance Auto-Sync</h3>
            </div>

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>DeepSeek API Key (Optional)</strong>
                <span className="mono-accent is-emerald">
                  {settings.deepseekApiKey ? "Connected" : "Off"}
                </span>
              </div>
              <div className="path-input-row">
                <input
                  type="password"
                  className="settings-input"
                  placeholder="sk-... (polls /user/balance live)"
                  value={deepseekKeyDraft}
                  onChange={(e) => setDeepseekKeyDraft(e.target.value)}
                />
                <button
                  type="button"
                  className="mini-save-btn"
                  onClick={async () => {
                    const nextKey = deepseekKeyDraft.trim() || null;
                    await patch({ deepseekApiKey: nextKey });
                    flash(
                      nextKey
                        ? "DeepSeek live balance sync enabled"
                        : "DeepSeek API key cleared",
                    );
                  }}
                >
                  Save
                </button>
                {settings.deepseekApiKey && (
                  <button
                    type="button"
                    className="mini-save-btn"
                    onClick={async () => {
                      setDeepseekKeyDraft("");
                      await patch({ deepseekApiKey: null });
                      flash("DeepSeek API key cleared");
                    }}
                    title="Remove saved DeepSeek API key"
                  >
                    Clear
                  </button>
                )}
              </div>
            </div>

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>OpenRouter API Key (Optional)</strong>
                <span className="mono-accent is-emerald">
                  {settings.openrouterApiKey ? "Connected" : "Off"}
                </span>
              </div>
              <div className="path-input-row">
                <input
                  type="password"
                  className="settings-input"
                  placeholder="sk-or-... (polls /api/v1/credits live)"
                  value={openrouterKeyDraft}
                  onChange={(e) => setOpenrouterKeyDraft(e.target.value)}
                />
                <button
                  type="button"
                  className="mini-save-btn"
                  onClick={async () => {
                    const nextKey = openrouterKeyDraft.trim() || null;
                    await patch({ openrouterApiKey: nextKey });
                    flash(
                      nextKey
                        ? "OpenRouter live balance sync enabled"
                        : "OpenRouter API key cleared",
                    );
                  }}
                >
                  Save
                </button>
                {settings.openrouterApiKey && (
                  <button
                    type="button"
                    className="mini-save-btn"
                    onClick={async () => {
                      setOpenrouterKeyDraft("");
                      await patch({ openrouterApiKey: null });
                      flash("OpenRouter API key cleared");
                    }}
                    title="Remove saved OpenRouter API key"
                  >
                    Clear
                  </button>
                )}
              </div>
            </div>
          </section>

          <section className="settings-card">
            <div className="settings-card-head">
              <Power size={13} />
              <h3>Custom Paths &amp; Backups</h3>
            </div>

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>
                  {isMac
                    ? "Custom `agy` Path (Optional)"
                    : "Custom `agy.exe` Path (Optional)"}
                </strong>
              </div>
              <div className="path-input-row">
                <input
                  type="text"
                  className="settings-input"
                  placeholder={
                    isMac
                      ? "Auto-detected (~/.local/bin, Homebrew, PATH)"
                      : "Auto-detected from PATH / LocalAppData"
                  }
                  value={agyPathDraft}
                  onChange={(e) => setAgyPathDraft(e.target.value)}
                />
                <button
                  type="button"
                  className="mini-save-btn"
                  onClick={async () => {
                    await patch({
                      agyPathOverride: agyPathDraft.trim() || null,
                    });
                    flash("Antigravity path saved");
                  }}
                >
                  Save
                </button>
              </div>
            </div>

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>
                  {isMac
                    ? "Custom `codex` Path (Optional)"
                    : "Custom `codex.exe` Path (Optional)"}
                </strong>
              </div>
              <div className="path-input-row">
                <input
                  type="text"
                  className="settings-input"
                  placeholder={
                    isMac
                      ? "Auto-detected (~/.local/bin, Homebrew, PATH)"
                      : "Auto-detected from PATH / LocalAppData"
                  }
                  value={codexPathDraft}
                  onChange={(e) => setCodexPathDraft(e.target.value)}
                />
                <button
                  type="button"
                  className="mini-save-btn"
                  onClick={async () => {
                    await patch({
                      codexPathOverride: codexPathDraft.trim() || null,
                    });
                    flash("Codex path saved");
                  }}
                >
                  Save
                </button>
              </div>
            </div>

            <div className="notif-test-grid">
              <button
                type="button"
                className="secondary-btn"
                onClick={async () => {
                  const savedPath = await onSaveBackupFile();
                  if (!savedPath) return;
                  const parts = savedPath.split(/[\\/]/).filter(Boolean);
                  const fileName = parts[parts.length - 1] ?? savedPath;
                  const folderName = parts[parts.length - 2] ?? "folder";
                  flash(`Saved ${fileName} to ${folderName}`);
                }}
                title="Save JSON backup directly to your Downloads folder"
              >
                <Download size={13} />
                <span>Save Backup</span>
              </button>

              <button
                type="button"
                className="secondary-btn"
                onClick={async () => {
                  const json = await onCopyBackupJson();
                  if (!json) return;
                  try {
                    await navigator.clipboard.writeText(json);
                    flash("Backup JSON copied to clipboard");
                  } catch {
                    flash("Could not access clipboard");
                  }
                }}
                title="Copy backup JSON to clipboard"
              >
                <Copy size={13} />
                <span>Copy JSON</span>
              </button>

              <button
                type="button"
                className="secondary-btn"
                onClick={async () => {
                  // Prevent Windows focus-loss auto-hide while native file dialog is open
                  await setBlurHideSuppressed(true).catch(() => {});
                  const release = () => {
                    window.removeEventListener("focus", release);
                    window.setTimeout(() => {
                      setBlurHideSuppressed(false).catch(() => {});
                    }, 400);
                  };
                  window.addEventListener("focus", release, { once: true });
                  fileInputRef.current?.click();
                }}
                title="Restore settings and manual services from a JSON backup"
              >
                <Upload size={13} />
                <span>Import</span>
              </button>
              <input
                ref={fileInputRef}
                type="file"
                accept="application/json,.json"
                style={{ display: "none" }}
                onChange={async (e) => {
                  const file = e.target.files?.[0];
                  e.target.value = "";
                  try {
                    if (!file) return;
                    const text = await file.text();
                    const ok = await onImportBackup(text);
                    if (ok) flash("Backup restored");
                  } finally {
                    setBlurHideSuppressed(false).catch(() => {});
                  }
                }}
              />
            </div>

            <div className="danger-actions">
              <button
                type="button"
                className="secondary-btn"
                onClick={async () => {
                  await onClearHistory();
                  flash("Usage history cleared");
                }}
              >
                <Trash2 size={13} />
                <span>Clear History</span>
              </button>

              <button type="button" className="danger-btn" onClick={onQuit}>
                <Power size={13} />
                <span>Quit App</span>
              </button>
            </div>
          </section>
        </>
      )}
    </div>
  );
};
