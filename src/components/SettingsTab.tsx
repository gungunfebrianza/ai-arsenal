import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  BatteryCharging,
  Bell,
  BellOff,
  BellRing,
  CheckCircle2,
  Copy,
  Download,
  FolderOpen,
  KeyRound,
  Keyboard,
  Link2,
  Moon,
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
  BackupPreview,
  CliDiagnostic,
  MenuBarDisplayMode,
  NotificationSoundStyle,
  PathValidationResult,
  ProviderMeta,
  ProviderSnapshot,
  ThemeMode,
  WindowHeightPreset,
} from "../types";
import { previewBackupJson, setBlurHideSuppressed } from "../api";
import { DEFAULT_PROVIDER_CATALOG } from "../utils/format";
import { isLinux, isMacOS, isWindows, keyStoreName } from "../utils/platform";
import { ArsenalSlidebar } from "./ArsenalSlidebar";
import { CountdownText, useMinuteClockMs } from "./ClockText";
import { BackupPreviewCard } from "./BackupPreviewCard";
import { DualRangeBar } from "./DualRangeBar";

export type SettingsSection = "general" | "alerts" | "providers";

interface SettingsTabProps {
  settings: AppSettings;
  providers: ProviderSnapshot[];
  providerCatalog?: ProviderMeta[];
  notificationPermission?: string | null;
  autostartEnabled: boolean;
  claudeBridgeInstalled: boolean;
  supportsWindowsAcrylic: boolean;
  hasDeepseekApiKey: boolean;
  hasOpenrouterApiKey: boolean;
  cliDiagnostics: CliDiagnostic[];
  rescanning: boolean;
  initialSection?: SettingsSection;
  onSectionChange?: (section: SettingsSection) => void;
  // IPC-backed actions resolve `true` on success. On failure the parent has
  // already shown an error toast, so callers must not show a success message.
  /** Sends only the changed fields (merged by the backend under its write lock). */
  onPatchSettings: (patch: Partial<AppSettings>) => Promise<boolean>;
  onSetLiveApiKey: (
    provider: "deepseek" | "openrouter",
    apiKey: string,
  ) => Promise<boolean>;
  onPreviewTheme?: (theme: ThemeMode | null) => void;
  onSnoozeAlerts: (hours: number | null) => Promise<boolean>;
  onToggleAutostart: (enabled: boolean) => Promise<boolean>;
  onToggleClaudeBridge: (enabled: boolean) => Promise<boolean>;
  onRescanClis: () => Promise<boolean>;
  onValidateCliPath: (path: string) => Promise<PathValidationResult>;
  onBrowseCliPath: () => Promise<string | null>;
  onPlayTestSound: (options?: {
    style?: NotificationSoundStyle;
    volume?: number;
    cue?: "test" | "reset" | "urgent" | "warn" | "critical";
  }) => Promise<boolean>;
  onSendTestAlert: (kind?: "default" | "reset") => Promise<boolean>;
  onSaveBackupFile: () => Promise<string | null>;
  onCopyBackupJson: () => Promise<string | null>;
  onBrowseBackupJson: () => Promise<string | null>;
  onImportBackup: (jsonText: string) => Promise<boolean>;
  onNotify: (msg: string) => void;
  onError: (msg: string) => void;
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

const MENU_BAR_MODES: { id: MenuBarDisplayMode; label: string }[] = [
  { id: "icon_only", label: "Icon Only" },
  { id: "lowest_pct", label: "Icon + %" },
  { id: "multi_summary", label: "Multi (A/C/L)" },
];

const WINDOW_HEIGHTS: { id: WindowHeightPreset; label: string }[] = [
  { id: "compact", label: "Compact" },
  { id: "standard", label: "Standard" },
  { id: "tall", label: "Tall" },
];

const MIN_UNUSED_OPTIONS = [1, 5, 10, 25];
const VIZ_BARS = [0, 1, 2, 3, 4, 5, 6];
const HOURS_24 = Array.from({ length: 24 }, (_, h) => h);

function formatHourOption(h: number): string {
  return `${String(h).padStart(2, "0")}:00`;
}

function formatKeyEventToShortcut(e: KeyboardEvent): string | null {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  if (mods.length === 0) return null;

  const ignoreKeys = new Set(["Control", "Alt", "Shift", "Meta"]);
  if (ignoreKeys.has(e.key)) return null;

  let keyName = e.key;
  if (keyName === " ") keyName = "Space";
  else if (keyName.length === 1) keyName = keyName.toUpperCase();
  else if (keyName.startsWith("Arrow")) keyName = keyName.replace("Arrow", "");

  return [...mods, keyName].join("+");
}

export const SettingsTab: React.FC<SettingsTabProps> = ({
  settings,
  providers,
  providerCatalog,
  notificationPermission,
  autostartEnabled,
  claudeBridgeInstalled,
  supportsWindowsAcrylic,
  hasDeepseekApiKey,
  hasOpenrouterApiKey,
  cliDiagnostics,
  rescanning,
  initialSection = "general",
  onSectionChange,
  onPatchSettings,
  onSetLiveApiKey,
  onPreviewTheme,
  onSnoozeAlerts,
  onToggleAutostart,
  onToggleClaudeBridge,
  onRescanClis,
  onValidateCliPath,
  onBrowseCliPath,
  onPlayTestSound,
  onSendTestAlert,
  onSaveBackupFile,
  onCopyBackupJson,
  onBrowseBackupJson,
  onImportBackup,
  onNotify,
  onError,
  onClearHistory,
  onQuit,
}) => {
  const fileInputRef = useRef<HTMLInputElement>(null);
  const vizTimerRef = useRef<number | null>(null);
  const isMac = isMacOS();
  const onLinux = isLinux();
  const autoDetectedHint = isMac
    ? "Auto-detected (~/.local/bin, Homebrew, PATH)"
    : onLinux
      ? "Auto-detected (~/.local/bin, PATH)"
      : "Auto-detected from PATH / LocalAppData";
  const hasTopBarText = isMac || onLinux;
  const shortcuts = isMac ? MAC_SHORTCUTS : WINDOWS_SHORTCUTS;

  const [section, setSection] = useState<SettingsSection>(initialSection);
  const [soundPlaying, setSoundPlaying] = useState(false);
  const [recordingHotkey, setRecordingHotkey] = useState(false);
  const [agyPathDraft, setAgyPathDraft] = useState(
    settings.agyPathOverride ?? "",
  );
  const [codexPathDraft, setCodexPathDraft] = useState(
    settings.codexPathOverride ?? "",
  );
  const [deepseekKeyDraft, setDeepseekKeyDraft] = useState("");
  const [openrouterKeyDraft, setOpenrouterKeyDraft] = useState("");
  const [agyValidation, setAgyValidation] =
    useState<PathValidationResult | null>(null);
  const [codexValidation, setCodexValidation] =
    useState<PathValidationResult | null>(null);
  const [warnDraft, setWarnDraft] = useState(settings.warnThresholdPct);
  const [critDraft, setCritDraft] = useState(settings.criticalThresholdPct);
  const [volumeDraft, setVolumeDraft] = useState(
    settings.notificationSoundVolume ?? 75,
  );

  useEffect(() => {
    setSection(initialSection);
  }, [initialSection]);

  const switchSection = (next: SettingsSection) => {
    setSection(next);
    onSectionChange?.(next);
  };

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
  }, [settings.agyPathOverride, settings.codexPathOverride]);

  // Live path validation with light debounce
  useEffect(() => {
    const trimmed = agyPathDraft.trim();
    if (!trimmed) {
      setAgyValidation(null);
      return;
    }
    let cancelled = false;
    const t = window.setTimeout(() => {
      onValidateCliPath(trimmed)
        .then((res) => {
          if (!cancelled) setAgyValidation(res);
        })
        .catch(() => {});
    }, 260);
    return () => {
      cancelled = true;
      window.clearTimeout(t);
    };
  }, [agyPathDraft, onValidateCliPath]);

  useEffect(() => {
    const trimmed = codexPathDraft.trim();
    if (!trimmed) {
      setCodexValidation(null);
      return;
    }
    let cancelled = false;
    const t = window.setTimeout(() => {
      onValidateCliPath(trimmed)
        .then((res) => {
          if (!cancelled) setCodexValidation(res);
        })
        .catch(() => {});
    }, 260);
    return () => {
      cancelled = true;
      window.clearTimeout(t);
    };
  }, [codexPathDraft, onValidateCliPath]);

  useEffect(() => {
    return () => {
      if (vizTimerRef.current !== null) {
        window.clearTimeout(vizTimerRef.current);
      }
    };
  }, []);

  const flash = useCallback((msg: string) => onNotify(msg), [onNotify]);

  const [pendingImport, setPendingImport] = useState<{
    jsonText: string;
    preview: BackupPreview;
  } | null>(null);
  const openImportPreview = async (jsonText: string) => {
    try {
      const preview = await previewBackupJson(jsonText);
      setPendingImport({ jsonText, preview });
    } catch (err) {
      onError(
        typeof err === "string"
          ? err
          : err instanceof Error
            ? err.message
            : "Could not read this backup",
      );
    }
  };

  // Only the changed fields are sent, so a stale `settings` prop can never
  // revert changes made elsewhere (EXT-002).
  const patch = useCallback(
    (partial: Partial<AppSettings>) => onPatchSettings(partial),
    [onPatchSettings],
  );

  // Interactive Global Hotkey Recorder
  useEffect(() => {
    if (!recordingHotkey) return;
    const onKey = async (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecordingHotkey(false);
        return;
      }
      const combo = formatKeyEventToShortcut(e);
      if (!combo) return;
      setRecordingHotkey(false);
      if (await patch({ globalShortcut: combo })) {
        flash(`Hotkey set to ${combo}`);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recordingHotkey, patch, flash]);

  const triggerSoundPreview = async (options?: {
    style?: NotificationSoundStyle;
    volume?: number;
    cue?: "test" | "reset" | "urgent" | "warn" | "critical";
  }): Promise<boolean> => {
    setSoundPlaying(true);
    if (vizTimerRef.current !== null) {
      window.clearTimeout(vizTimerRef.current);
    }
    vizTimerRef.current = window.setTimeout(() => {
      vizTimerRef.current = null;
      setSoundPlaying(false);
    }, 820);
    return onPlayTestSound(options);
  };

  // Dynamic tray metric options derived from live providers + sensible fallbacks
  const trayMetricOptions = useMemo(() => {
    const opts: { value: string; label: string }[] = [
      { value: "lowest_all", label: "Lowest Across All Live Providers (Auto)" },
    ];
    const seen = new Set<string>(["lowest_all"]);
    const addOpt = (value: string, label: string) => {
      if (!seen.has(value)) {
        seen.add(value);
        opts.push({ value, label });
      }
    };
    for (const p of providers) {
      addOpt(`lowest_${p.id}`, `${p.name} — Lowest Bucket`);
      for (const g of p.groups) {
        for (const b of g.buckets) {
          addOpt(b.id, `${p.name} — ${g.name} (${b.window})`);
        }
      }
    }
    // Keep fallback options if providers haven't loaded yet or a bucket is hidden
    addOpt("lowest_antigravity", "Antigravity — Lowest Bucket");
    addOpt("gemini-5h", "Antigravity — Gemini 5-Hour");
    addOpt("gemini-weekly", "Antigravity — Gemini Weekly");
    addOpt("lowest_codex", "OpenAI Codex — Lowest Bucket");
    addOpt("codex-5h", "OpenAI Codex — 5-Hour Limit");
    addOpt("codex-weekly", "OpenAI Codex — Weekly Limit");
    addOpt("lowest_claude", "Claude Code — Lowest Bucket");
    addOpt("claude-5h", "Claude Code — 5-Hour Limit");
    addOpt("claude-weekly", "Claude Code — Weekly Limit");
    return opts;
  }, [providers]);

  const cliCatalog = useMemo(() => {
    const source =
      providerCatalog && providerCatalog.length > 0
        ? providerCatalog
        : DEFAULT_PROVIDER_CATALOG;
    return source
      .filter((p) => p.kind === "cli")
      .map((p) => ({ id: p.id, label: p.name }));
  }, [providerCatalog]);

  const orderedProviders = useMemo(() => {
    const order = settings.providerOrder?.length
      ? settings.providerOrder
      : cliCatalog.map((p) => p.id);
    return [...cliCatalog].sort((a, b) => {
      const ia = order.indexOf(a.id);
      const ib = order.indexOf(b.id);
      return (ia === -1 ? 99 : ia) - (ib === -1 ? 99 : ib);
    });
  }, [cliCatalog, settings.providerOrder]);

  const toggleProviderVisible = async (id: string) => {
    const hidden = new Set(settings.hiddenProviders ?? []);
    if (hidden.has(id)) {
      hidden.delete(id);
    } else {
      const isCli = cliCatalog.some((p) => p.id === id);
      const hiddenCliCount = cliCatalog.filter((p) => hidden.has(p.id)).length;
      if (isCli && cliCatalog.length - hiddenCliCount <= 1) {
        onError("Keep at least one live provider enabled.");
        return;
      }
      hidden.add(id);
    }
    await patch({ hiddenProviders: Array.from(hidden) });
  };

  const moveProvider = async (index: number, dir: -1 | 1) => {
    const ids = orderedProviders.map((p) => p.id);
    const nextIdx = index + dir;
    if (nextIdx < 0 || nextIdx >= ids.length) return;
    const [moved] = ids.splice(index, 1);
    ids.splice(nextIdx, 0, moved);
    await patch({ providerOrder: ids });
  };

  const nowMs = useMinuteClockMs();
  const isSnoozedNow = useMemo(() => {
    if (!settings.snoozeUntil) return false;
    const ts = Date.parse(settings.snoozeUntil);
    return !Number.isNaN(ts) && ts > nowMs;
  }, [settings.snoozeUntil, nowMs]);

  const saveAgyPath = async () => {
    const trimmed = agyPathDraft.trim();
    if (trimmed) {
      try {
        const fresh = await onValidateCliPath(trimmed);
        setAgyValidation(fresh);
        if (!fresh.executable) {
          onError("Selected agy path does not exist or is not executable.");
          return;
        }
      } catch (err) {
        onError(
          err instanceof Error ? err.message : "Unable to validate agy path.",
        );
        return;
      }
    }
    if (await patch({ agyPathOverride: trimmed || null })) {
      flash("Antigravity path saved");
    }
  };

  const saveCodexPath = async () => {
    const trimmed = codexPathDraft.trim();
    if (trimmed) {
      try {
        const fresh = await onValidateCliPath(trimmed);
        setCodexValidation(fresh);
        if (!fresh.executable) {
          onError("Selected codex path does not exist or is not executable.");
          return;
        }
      } catch (err) {
        onError(
          err instanceof Error ? err.message : "Unable to validate codex path.",
        );
        return;
      }
    }
    if (await patch({ codexPathOverride: trimmed || null })) {
      flash("Codex path saved");
    }
  };

  const agyDirty = agyPathDraft.trim() !== (settings.agyPathOverride ?? "");
  const codexDirty =
    codexPathDraft.trim() !== (settings.codexPathOverride ?? "");
  const detectedCount = cliDiagnostics.filter((d) => d.found).length;
  const subIdx = section === "general" ? 0 : section === "alerts" ? 1 : 2;
  const isCustomHotkey =
    Boolean(settings.globalShortcut) &&
    !shortcuts.some((s) => s.value === settings.globalShortcut);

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
          onClick={() => switchSection("general")}
        >
          <Sliders size={11} />
          <span>General</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={section === "alerts"}
          className={`settings-subtab ${section === "alerts" ? "is-active" : ""}`}
          onClick={() => switchSection("alerts")}
        >
          <Bell size={11} />
          <span>Alerts &amp; Sound</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={section === "providers"}
          className={`settings-subtab ${section === "providers" ? "is-active" : ""}`}
          onClick={() => switchSection("providers")}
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
              <h3>Appearance &amp; Window</h3>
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

            {!isMac && supportsWindowsAcrylic && (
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

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>Flyout Height</strong>
                <span className="mono-accent is-emerald">
                  {settings.windowHeightPreset ?? "standard"}
                </span>
              </div>
              <div className="segmented-pills is-three">
                {WINDOW_HEIGHTS.map((h) => (
                  <button
                    key={h.id}
                    type="button"
                    className={`seg-pill ${(settings.windowHeightPreset ?? "standard") === h.id ? "is-active" : ""}`}
                    onClick={() => patch({ windowHeightPreset: h.id })}
                  >
                    {h.label}
                  </button>
                ))}
              </div>
            </div>
          </section>

          <section className="settings-card">
            <div className="settings-card-head">
              <Sliders size={13} />
              <h3>{isMac ? "Menu Bar & Behavior" : "Tray & Behavior"}</h3>
            </div>

            <div className="setting-row">
              <div>
                <strong>
                  {isWindows() ? "Start with Windows" : "Start at Login"}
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
                  if (!(await onToggleAutostart(!autostartEnabled))) return;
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

            <div className="setting-row">
              <div>
                <strong>
                  <BatteryCharging
                    size={11}
                    style={{ verticalAlign: "-1px", marginRight: 5 }}
                  />
                  Smart Battery Polling
                </strong>
                <span>
                  Slow background polling 2× when hidden &amp; all quotas are
                  healthy
                </span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={Boolean(settings.smartPollingEnabled)}
                className={`toggle-switch ${settings.smartPollingEnabled ? "is-on" : ""}`}
                onClick={() =>
                  patch({ smartPollingEnabled: !settings.smartPollingEnabled })
                }
              >
                <span className="toggle-knob" />
              </button>
            </div>

            {hasTopBarText && (
              <div className="setting-row is-stacked">
                <div className="setting-label-row">
                  <strong>{isMac ? "Menu Bar" : "Top Bar"} Readout Style</strong>
                </div>
                <div className="segmented-pills is-three">
                  {MENU_BAR_MODES.map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      className={`seg-pill ${(settings.menuBarDisplayMode ?? "lowest_pct") === m.id ? "is-active" : ""}`}
                      onClick={() => patch({ menuBarDisplayMode: m.id })}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
              </div>
            )}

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
                {trayMetricOptions.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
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
                <button
                  type="button"
                  className={`hotkey-record-btn ${recordingHotkey ? "is-recording" : ""}`}
                  onClick={() => setRecordingHotkey((v) => !v)}
                >
                  {recordingHotkey
                    ? "Press keys… (Esc cancel)"
                    : isCustomHotkey
                      ? `Custom: ${settings.globalShortcut}`
                      : "Record Custom"}
                </button>
              </div>
              <div className="segmented-pills is-four">
                {shortcuts.map((opt) => (
                  <button
                    key={opt.label}
                    type="button"
                    className={`seg-pill ${(settings.globalShortcut ?? null) === opt.value ? "is-active" : ""}`}
                    onClick={async () => {
                      setRecordingHotkey(false);
                      if (!(await patch({ globalShortcut: opt.value }))) return;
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
                  : "Enable Desktop Notifications"}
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
              Desktop notifications are off. Settings below are preserved but
              paused until re-enabled.
            </div>
          )}

          <div
            className={`alerts-body ${!settings.notificationsEnabled ? "is-alerts-muted" : ""}`}
          >
            {/* Quick Snooze Bar */}
            <div className="snooze-row">
              <div className="snooze-label">
                <BellOff size={12} />
                <span>
                  {isSnoozedNow ? (
                    <>
                      Alerts snoozed (resumes in{" "}
                      <CountdownText
                        isoTime={settings.snoozeUntil}
                        compact
                      />
                      )
                    </>
                  ) : (
                    "Temporarily silence alerts"
                  )}
                </span>
              </div>
              {isSnoozedNow ? (
                <button
                  type="button"
                  className="head-inline-btn is-active-snooze"
                  onClick={async () => {
                    if (await onSnoozeAlerts(null)) flash("Alerts resumed");
                  }}
                >
                  Resume
                </button>
              ) : (
                <button
                  type="button"
                  className="head-inline-btn"
                  disabled={!settings.notificationsEnabled}
                  onClick={async () => {
                    if (await onSnoozeAlerts(2)) {
                      flash("Alerts snoozed for 2 hours");
                    }
                  }}
                >
                  Snooze 2h
                </button>
              )}
            </div>

            {notificationPermission === "denied" && (
              <div className="setting-row">
                <div>
                  <strong>OS Notification Permission Denied</strong>
                  <span>
                    Enable AI Arsenal in your system notification settings to receive desktop alerts.
                  </span>
                </div>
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
                disabled={!settings.notificationsEnabled}
                aria-checked={settings.notificationSoundEnabled}
                className={`toggle-switch ${settings.notificationSoundEnabled ? "is-on" : ""}`}
                onClick={async () => {
                  const nextOn = !settings.notificationSoundEnabled;
                  const ok = await patch({ notificationSoundEnabled: nextOn });
                  if (ok && nextOn) {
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
                        disabled={!settings.notificationsEnabled}
                        className={`seg-pill ${settings.notificationSoundStyle === st.id ? "is-active" : ""}`}
                        onClick={async () => {
                          if (!(await patch({ notificationSoundStyle: st.id }))) {
                            return;
                          }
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
                      accentColor="var(--emerald)"
                      compact
                      hideSteppers
                      disableHealthColors
                      disabled={!settings.notificationsEnabled}
                      onChange={(v) =>
                        setVolumeDraft(Math.max(10, Math.round(v)))
                      }
                      onCommit={async (v) => {
                        const nextVol = Math.max(10, Math.round(v));
                        if (!(await patch({ notificationSoundVolume: nextVol }))) {
                          return;
                        }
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
                <strong>Unused Quota Reset Reminders</strong>
                <span>
                  Notify 1 day before, 12h before, &amp; hourly in the final 12h
                  while any coding agent still has unused quota
                </span>
              </div>
              <button
                type="button"
                role="switch"
                disabled={!settings.notificationsEnabled}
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
                      disabled={!settings.notificationsEnabled}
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

            <div className="setting-row">
              <div>
                <strong>Quota Is Back Alerts</strong>
                <span>Notify when a limit that ran low has reset</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-label="Quota is back alerts"
                disabled={!settings.notificationsEnabled}
                aria-checked={settings.quotaBackAlertsEnabled}
                className={`toggle-switch ${settings.quotaBackAlertsEnabled ? "is-on" : ""}`}
                onClick={() =>
                  patch({
                    quotaBackAlertsEnabled: !settings.quotaBackAlertsEnabled,
                  })
                }
              >
                <span className="toggle-knob" />
              </button>
            </div>

            {/* Quiet Hours */}
            <div className="setting-row">
              <div>
                <strong>
                  <Moon
                    size={11}
                    style={{ verticalAlign: "-1px", marginRight: 5 }}
                  />
                  Quiet Hours (Do Not Disturb)
                </strong>
                <span>Silence desktop popups &amp; chimes overnight</span>
              </div>
              <button
                type="button"
                role="switch"
                disabled={!settings.notificationsEnabled}
                aria-checked={Boolean(settings.quietHoursEnabled)}
                className={`toggle-switch ${settings.quietHoursEnabled ? "is-on" : ""}`}
                onClick={() =>
                  patch({ quietHoursEnabled: !settings.quietHoursEnabled })
                }
              >
                <span className="toggle-knob" />
              </button>
            </div>

            {settings.quietHoursEnabled && (
              <div className="quiet-hours-grid">
                <label className="field">
                  <span>From (Local)</span>
                  <select
                    className="settings-select"
                    disabled={!settings.notificationsEnabled}
                    value={settings.quietHoursStart ?? 23}
                    onChange={(e) =>
                      patch({ quietHoursStart: Number(e.target.value) })
                    }
                  >
                    {HOURS_24.map((h) => (
                      <option key={h} value={h}>
                        {formatHourOption(h)}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="field">
                  <span>Until (Local)</span>
                  <select
                    className="settings-select"
                    disabled={!settings.notificationsEnabled}
                    value={settings.quietHoursEnd ?? 8}
                    onChange={(e) =>
                      patch({ quietHoursEnd: Number(e.target.value) })
                    }
                  >
                    {HOURS_24.map((h) => (
                      <option key={h} value={h}>
                        {formatHourOption(h)}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
            )}

            <div className="setting-divider" />

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>Quota Alert Thresholds</strong>
                <span className="mono-accent is-amber">
                  Crit {critDraft}% · Warn {warnDraft}%
                </span>
              </div>
              <DualRangeBar
                criticalPct={critDraft}
                warnPct={warnDraft}
                disabled={!settings.notificationsEnabled}
                onChange={(nextCrit, nextWarn) => {
                  setCritDraft(nextCrit);
                  setWarnDraft(nextWarn);
                }}
                onCommit={(finalCrit, finalWarn) => {
                  patch({
                    criticalThresholdPct: finalCrit,
                    warnThresholdPct: finalWarn,
                  });
                }}
              />
            </div>

            <div className="notif-test-grid">
              <button
                type="button"
                className="secondary-btn"
                onClick={async () => {
                  const ok = await triggerSoundPreview({
                    style: settings.notificationSoundStyle,
                    volume: volumeDraft,
                    cue: "reset",
                  });
                  if (ok) flash("Played sound preview");
                }}
                title="Preview the selected notification sound"
              >
                <Volume2 size={13} />
                <span>Test Sound</span>
              </button>

              <button
                type="button"
                className="secondary-btn"
                disabled={!settings.notificationsEnabled}
                onClick={async () => {
                  if (!(await onSendTestAlert("reset"))) return;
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
                disabled={!settings.notificationsEnabled}
                onClick={async () => {
                  if (!(await onSendTestAlert("default"))) return;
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
          </div>
        </section>
      )}

      {section === "providers" && (
        <>
          <section className="settings-card">
            <div className="settings-card-head">
              <Terminal size={13} />
              <h3>Live Providers &amp; Order</h3>
              <button
                type="button"
                className="head-inline-btn"
                onClick={async () => {
                  if (await onRescanClis()) flash("Re-scanned local AI CLIs");
                }}
                disabled={rescanning}
                title="Clear CLI cache and re-scan PATH / Homebrew / ~/.local/bin"
              >
                <RefreshCw size={11} className={rescanning ? "spin" : ""} />
                <span>Re-scan</span>
              </button>
            </div>

            <div className="provider-mgr-list">
              {orderedProviders.map((item, idx) => {
                const diag = cliDiagnostics.find((d) => d.id === item.id);
                const isEnabled = !(settings.hiddenProviders ?? []).includes(
                  item.id,
                );
                return (
                  <div
                    key={item.id}
                    className={`cli-diag-row ${diag?.found ? "is-found" : "is-missing"} ${!isEnabled ? "is-hidden-prov" : ""}`}
                  >
                    <span className="cli-diag-icon">
                      {diag?.found ? (
                        <CheckCircle2 size={13} />
                      ) : (
                        <XCircle size={13} />
                      )}
                    </span>
                    <div className="cli-diag-text">
                      <strong>{item.label}</strong>
                      <span title={diag?.resolvedPath ?? "Not detected"}>
                        {diag?.found && diag.resolvedPath
                          ? diag.resolvedPath
                          : "Not detected — install or set custom path below"}
                      </span>
                    </div>
                    <div className="provider-mgr-controls">
                      <button
                        type="button"
                        className="icon-ghost-btn is-sm"
                        disabled={idx === 0}
                        onClick={() => moveProvider(idx, -1)}
                        title="Move up"
                        aria-label={`Move ${item.label} up`}
                      >
                        <ArrowUp size={11} />
                      </button>
                      <button
                        type="button"
                        className="icon-ghost-btn is-sm"
                        disabled={idx === orderedProviders.length - 1}
                        onClick={() => moveProvider(idx, 1)}
                        title="Move down"
                        aria-label={`Move ${item.label} down`}
                      >
                        <ArrowDown size={11} />
                      </button>
                      <button
                        type="button"
                        role="switch"
                        aria-checked={isEnabled}
                        aria-label={`Show ${item.label}`}
                        className={`toggle-switch is-compact ${isEnabled ? "is-on" : ""}`}
                        onClick={() => toggleProviderVisible(item.id)}
                      >
                        <span className="toggle-knob" />
                      </button>
                    </div>
                  </div>
                );
              })}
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
                  Shows live 5h &amp; 7d quota. Needs{" "}
                  <code className="inline-code">statusline-toolkit</code> as
                  Claude Code&apos;s status line
                </span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={claudeBridgeInstalled}
                className={`toggle-switch ${claudeBridgeInstalled ? "is-on" : ""}`}
                onClick={async () => {
                  if (!(await onToggleClaudeBridge(!claudeBridgeInstalled))) {
                    return;
                  }
                  flash(
                    !claudeBridgeInstalled
                      ? "Bridge linked. Send a prompt in Claude Code to get your limits"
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
                <strong title="DeepSeek API">DeepSeek API Key (Optional)</strong>
                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  {(settings.hiddenProviders ?? []).includes("deepseek-api") && (
                    <button
                      type="button"
                      className="head-inline-btn"
                      onClick={() => toggleProviderVisible("deepseek-api")}
                    >
                      Show card
                    </button>
                  )}
                  <span className="mono-accent is-emerald">
                    {hasDeepseekApiKey ? "Connected (Encrypted)" : "Off"}
                  </span>
                </div>
              </div>
              <div className="path-input-row">
                <input
                  type="password"
                  className="settings-input"
                  placeholder={
                    hasDeepseekApiKey
                      ? `Stored in ${keyStoreName()} (paste to replace)`
                      : "sk-... (polls /user/balance live)"
                  }
                  value={deepseekKeyDraft}
                  onChange={(e) => setDeepseekKeyDraft(e.target.value)}
                />
                <button
                  type="button"
                  className="mini-save-btn"
                  disabled={!deepseekKeyDraft.trim()}
                  onClick={async () => {
                    const nextKey = deepseekKeyDraft.trim();
                    if (!nextKey) return;
                    // Keep the draft if storing failed so the user can retry.
                    if (await onSetLiveApiKey("deepseek", nextKey)) {
                      setDeepseekKeyDraft("");
                    }
                  }}
                >
                  Save
                </button>
                {hasDeepseekApiKey && (
                  <button
                    type="button"
                    className="mini-save-btn is-danger-text"
                    onClick={async () => {
                      setDeepseekKeyDraft("");
                      await onSetLiveApiKey("deepseek", "");
                    }}
                    title="Remove saved DeepSeek API key from secure vault"
                  >
                    Clear
                  </button>
                )}
              </div>
            </div>

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong title="OpenRouter API">OpenRouter API Key (Optional)</strong>
                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  {(settings.hiddenProviders ?? []).includes("openrouter-api") && (
                    <button
                      type="button"
                      className="head-inline-btn"
                      onClick={() => toggleProviderVisible("openrouter-api")}
                    >
                      Show card
                    </button>
                  )}
                  <span className="mono-accent is-emerald">
                    {hasOpenrouterApiKey ? "Connected (Encrypted)" : "Off"}
                  </span>
                </div>
              </div>
              <div className="path-input-row">
                <input
                  type="password"
                  className="settings-input"
                  placeholder={
                    hasOpenrouterApiKey
                      ? `Stored in ${keyStoreName()} (paste to replace)`
                      : "sk-or-... (polls /api/v1/credits live)"
                  }
                  value={openrouterKeyDraft}
                  onChange={(e) => setOpenrouterKeyDraft(e.target.value)}
                />
                <button
                  type="button"
                  className="mini-save-btn"
                  disabled={!openrouterKeyDraft.trim()}
                  onClick={async () => {
                    const nextKey = openrouterKeyDraft.trim();
                    if (!nextKey) return;
                    if (await onSetLiveApiKey("openrouter", nextKey)) {
                      setOpenrouterKeyDraft("");
                    }
                  }}
                >
                  Save
                </button>
                {hasOpenrouterApiKey && (
                  <button
                    type="button"
                    className="mini-save-btn is-danger-text"
                    onClick={async () => {
                      setOpenrouterKeyDraft("");
                      await onSetLiveApiKey("openrouter", "");
                    }}
                    title="Remove saved OpenRouter API key from secure vault"
                  >
                    Clear
                  </button>
                )}
              </div>
            </div>
          </section>

          <section className="settings-card">
            <div className="settings-card-head">
              <Download size={13} />
              <h3>Custom Paths &amp; Backups</h3>
            </div>

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>
                  Custom <code className="inline-code">{isWindows() ? "agy.exe" : "agy"}</code>{" "}
                  Path (Optional)
                </strong>
                {agyValidation && (
                  <span
                    className={`path-status-tag ${agyValidation.executable ? "is-ok" : "is-err"}`}
                  >
                    {agyValidation.executable
                      ? "Executable ✓"
                      : agyValidation.exists
                        ? "Not executable"
                        : "Not found"}
                  </span>
                )}
              </div>
              <div className="path-input-row">
                <input
                  type="text"
                  className="settings-input"
                  placeholder={
                    autoDetectedHint
                  }
                  value={agyPathDraft}
                  onChange={(e) => setAgyPathDraft(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      saveAgyPath();
                    }
                  }}
                />
                <button
                  type="button"
                  className="mini-action-btn"
                  title="Browse for executable"
                  aria-label="Browse for agy executable"
                  onClick={async () => {
                    const picked = await onBrowseCliPath();
                    if (picked) setAgyPathDraft(picked);
                  }}
                >
                  <FolderOpen size={12} />
                </button>
                <button
                  type="button"
                  className={`mini-save-btn ${agyDirty ? "is-dirty" : ""}`}
                  onClick={saveAgyPath}
                >
                  Save
                </button>
              </div>
            </div>

            <div className="setting-row is-stacked">
              <div className="setting-label-row">
                <strong>
                  Custom{" "}
                  <code className="inline-code">
                    {isWindows() ? "codex.exe" : "codex"}
                  </code>{" "}
                  Path (Optional)
                </strong>
                {codexValidation && (
                  <span
                    className={`path-status-tag ${codexValidation.executable ? "is-ok" : "is-err"}`}
                  >
                    {codexValidation.executable
                      ? "Executable ✓"
                      : codexValidation.exists
                        ? "Not executable"
                        : "Not found"}
                  </span>
                )}
              </div>
              <div className="path-input-row">
                <input
                  type="text"
                  className="settings-input"
                  placeholder={
                    autoDetectedHint
                  }
                  value={codexPathDraft}
                  onChange={(e) => setCodexPathDraft(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      saveCodexPath();
                    }
                  }}
                />
                <button
                  type="button"
                  className="mini-action-btn"
                  title="Browse for executable"
                  aria-label="Browse for codex executable"
                  onClick={async () => {
                    const picked = await onBrowseCliPath();
                    if (picked) setCodexPathDraft(picked);
                  }}
                >
                  <FolderOpen size={12} />
                </button>
                <button
                  type="button"
                  className={`mini-save-btn ${codexDirty ? "is-dirty" : ""}`}
                  onClick={saveCodexPath}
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
                    onError("Could not access clipboard");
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
                  const hasTauri = Boolean(
                    (window as unknown as { __TAURI_INTERNALS__?: unknown })
                      .__TAURI_INTERNALS__,
                  );
                  if (hasTauri) {
                    try {
                      const jsonText = await onBrowseBackupJson();
                      if (!jsonText) return;
                      await openImportPreview(jsonText);
                    } catch (err) {
                      onError(
                        err instanceof Error
                          ? err.message
                          : "Failed to open backup file",
                      );
                    }
                    return;
                  }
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
                    await openImportPreview(text);
                  } finally {
                    setBlurHideSuppressed(false).catch(() => {});
                  }
                }}
              />
            </div>

            {pendingImport && (
              <BackupPreviewCard
                preview={pendingImport.preview}
                onCancel={() => setPendingImport(null)}
                onConfirm={async () => {
                  const ok = await onImportBackup(pendingImport.jsonText);
                  if (ok) setPendingImport(null);
                }}
              />
            )}

            <button
              type="button"
              className="secondary-btn is-full"
              onClick={onClearHistory}
            >
              <Trash2 size={13} />
              <span>Clear Burn-Rate History (Undoable)</span>
            </button>
          </section>
        </>
      )}

      {/* Consistent footer across all Settings sections */}
      <footer className="settings-footer-bar">
        <span className="settings-version">AI Arsenal v0.1.0</span>
        <button type="button" className="danger-btn is-compact-btn" onClick={onQuit}>
          <Power size={12} />
          <span>Quit App</span>
        </button>
      </footer>
    </div>
  );
};
