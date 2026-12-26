import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  AlertCircle,
  CheckCircle2,
  ClipboardCopy,
  Command,
  LayoutGrid,
  Maximize2,
  Minimize2,
  Minus,
  Pin,
  PinOff,
  RefreshCw,
  RotateCcw,
  Rows3,
  Settings,
  SlidersHorizontal,
  X,
} from "lucide-react";
import {
  clearUsageHistory,
  deleteManualService,
  exportBackupJson,
  exportBackupToDownloads,
  getDashboardState,
  hideWindow,
  importBackupJson,
  isWindowVisible,
  onDashboardUpdated,
  onVisibilityChanged,
  playTestSound,
  quitApp,
  refreshNow,
  reorderManualServices,
  sendTestNotification,
  setAutostart,
  setClaudeBridge,
  setMiniMode,
  setWindowTheme,
  updateManualServiceValue,
  updateSettings,
  upsertManualService,
} from "./api";
import type {
  AppSettings,
  DashboardPayload,
  ManualService,
  ManualServiceInput,
  NotificationSoundStyle,
  ThemeMode,
} from "./types";
import {
  RelativeTimeText,
  setNativeWindowVisible,
} from "./components/ClockText";
import { CommandPalette } from "./components/CommandPalette";
import {
  LiveProvidersTab,
  type HudDensity,
} from "./components/LiveProvidersTab";
import { ManualServicesTab } from "./components/ManualServicesTab";
import { SettingsTab } from "./components/SettingsTab";
import { buildFleetStatusReport, getHealthColor } from "./utils/format";
import { isMacOS } from "./utils/platform";

type ActiveTab = "live" | "manual" | "settings";

const DEFAULT_SETTINGS: AppSettings = {
  pollIntervalSecs: 60,
  notificationsEnabled: true,
  notificationSoundEnabled: true,
  notificationSoundStyle: "chime",
  notificationSoundVolume: 75,
  resetRemindersEnabled: true,
  resetReminderMinRemainingPct: 1,
  warnThresholdPct: 20,
  criticalThresholdPct: 10,
  trayMetric: "lowest_all",
  pinWindow: false,
  theme: "obsidian",
  globalShortcut: "Ctrl+Shift+A",
  agyPathOverride: null,
  codexPathOverride: null,
  deepseekApiKey: null,
  openrouterApiKey: null,
  windowsAcrylic: false,
};

function formatIpcError(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  return "Action failed. Please try again.";
}

export const App: React.FC = () => {
  const [tab, setTab] = useState<ActiveTab>(() => {
    const q = new URLSearchParams(window.location.search).get("tab");
    if (q === "manual" || q === "settings" || q === "live") return q;
    return "live";
  });
  const [hudDensity, setHudDensity] = useState<HudDensity>(() => {
    try {
      const saved = window.localStorage.getItem("arsenal:hud-density");
      if (saved === "detailed" || saved === "bento") return saved;
    } catch {
      // ignore storage errors
    }
    return "bento";
  });
  const [providerFilterId, setProviderFilterId] = useState<string>("all");
  const [data, setData] = useState<DashboardPayload>({
    revision: 0,
    providers: [],
    manualServices: [],
    burnRates: [],
    expiringQuotas: [],
    cliDiagnostics: [],
    settings: DEFAULT_SETTINGS,
    autostartEnabled: false,
    claudeBridgeInstalled: false,
    lastPollAt: null,
  });
  const [refreshing, setRefreshing] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [miniMode, setMiniModeState] = useState(false);
  const [previewTheme, setPreviewTheme] = useState<ThemeMode | null>(null);
  const [focusedManualId, setFocusedManualId] = useState<string | null>(null);
  const [windowVisible, setWindowVisible] = useState(true);
  const [deletedUndo, setDeletedUndo] = useState<{
    svc: ManualService;
    index: number;
  } | null>(null);
  const [errorToast, setErrorToast] = useState<string | null>(null);
  const [successToast, setSuccessToast] = useState<string | null>(null);
  const shellRef = useRef<HTMLDivElement>(null);
  const isMac = isMacOS();

  useEffect(() => {
    document.documentElement.classList.toggle("is-macos", isMac);
  }, [isMac]);

  const applyPayload = useCallback((next: DashboardPayload) => {
    setData((prev) => {
      if (next.revision < prev.revision) return prev;
      if (next.revision > 0 && next.revision === prev.revision) return prev;
      return next;
    });
  }, []);

  const reportError = useCallback((err: unknown) => {
    setSuccessToast(null);
    setErrorToast(formatIpcError(err));
  }, []);

  const reportSuccess = useCallback((msg: string) => {
    setErrorToast(null);
    setSuccessToast(msg);
  }, []);

  useEffect(() => {
    if (!errorToast) return;
    const t = window.setTimeout(() => setErrorToast(null), 5000);
    return () => window.clearTimeout(t);
  }, [errorToast]);

  useEffect(() => {
    if (!successToast) return;
    const t = window.setTimeout(() => setSuccessToast(null), 3200);
    return () => window.clearTimeout(t);
  }, [successToast]);

  useEffect(() => {
    if (!deletedUndo) return;
    const t = window.setTimeout(() => setDeletedUndo(null), 5500);
    return () => window.clearTimeout(t);
  }, [deletedUndo]);

  // Clear any transient theme skin hover preview when switching tabs via keyboard
  useEffect(() => {
    setPreviewTheme(null);
  }, [tab]);

  // Sync theme token (or live hover preview) & Windows 11 DWM Acrylic chrome
  useEffect(() => {
    const mode = previewTheme ?? data.settings.theme ?? "obsidian";
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const apply = () => {
      const resolved =
        mode === "system" ? (mq.matches ? "light" : "obsidian") : mode;
      document.documentElement.dataset.theme = resolved;
      const acrylicOn =
        !isMac &&
        Boolean(data.settings.windowsAcrylic) &&
        (resolved === "glass" || resolved === "cyber");
      document.documentElement.classList.toggle("is-acrylic", acrylicOn);
      setWindowTheme(resolved, acrylicOn).catch(() => {});
    };
    apply();
    if (mode === "system") {
      mq.addEventListener("change", apply);
      return () => mq.removeEventListener("change", apply);
    }
  }, [data.settings.theme, data.settings.windowsAcrylic, isMac, previewTheme]);

  // Re-trigger flyout reveal animation & deterministically pause/resume 1s clock
  // via both DOM visibilitychange and native Tauri window visibility events (macOS WKWebView)
  useEffect(() => {
    const triggerReveal = () => {
      if (!shellRef.current) return;
      const el = shellRef.current;
      el.classList.remove("is-revealing");
      void el.offsetWidth;
      el.classList.add("is-revealing");
    };

    const onVis = () => {
      if (!document.hidden) {
        triggerReveal();
      }
    };
    document.addEventListener("visibilitychange", onVis);

    let disposed = false;
    let unlistenVis: (() => void) | undefined;

    // Query initial visibility once so `--minimized` login launches stay paused at 0 ticks
    isWindowVisible()
      .then((visible) => {
        if (!disposed) {
          setWindowVisible(visible);
          setNativeWindowVisible(visible);
        }
      })
      .catch(() => {});

    onVisibilityChanged((visible) => {
      if (disposed) return;
      setWindowVisible(visible);
      setNativeWindowVisible(visible);
      if (visible) triggerReveal();
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenVis = fn;
      }
    });

    return () => {
      disposed = true;
      document.removeEventListener("visibilitychange", onVis);
      unlistenVis?.();
    };
  }, []);

  const toggleHudDensity = useCallback(() => {
    setHudDensity((prev) => {
      const next: HudDensity = prev === "bento" ? "detailed" : "bento";
      try {
        window.localStorage.setItem("arsenal:hud-density", next);
      } catch {
        // ignore
      }
      return next;
    });
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    getDashboardState()
      .then((payload) => {
        if (!disposed) applyPayload(payload);
      })
      .catch((err) => {
        if (!disposed) reportError(err);
      });

    onDashboardUpdated((payload) => {
      if (!disposed) applyPayload(payload);
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [applyPayload, reportError]);

  const runPayloadAction = useCallback(
    async (action: () => Promise<DashboardPayload>) => {
      try {
        const payload = await action();
        applyPayload(payload);
      } catch (err) {
        reportError(err);
      }
    },
    [applyPayload, reportError],
  );

  const handleRefresh = useCallback(async () => {
    setRefreshing(true);
    try {
      const payload = await refreshNow();
      applyPayload(payload);
    } catch (err) {
      reportError(err);
    } finally {
      setRefreshing(false);
    }
  }, [applyPayload, reportError]);

  const handleUpdateSettings = useCallback(
    (next: AppSettings) => runPayloadAction(() => updateSettings(next)),
    [runPayloadAction],
  );

  const handleTogglePin = useCallback(async () => {
    await handleUpdateSettings({
      ...data.settings,
      pinWindow: !data.settings.pinWindow,
    });
  }, [data.settings, handleUpdateSettings]);

  const computeMiniHeight = useCallback(
    (providerCount: number) => (providerCount > 3 ? 256 : 196),
    [],
  );

  const handleToggleMiniMode = useCallback(() => {
    setMiniModeState((prev) => {
      const next = !prev;
      if (next) setTab("live");
      setMiniMode(next, computeMiniHeight(data.providers.length)).catch(
        () => {},
      );
      return next;
    });
  }, [computeMiniHeight, data.providers.length]);

  const openCommandPalette = useCallback(() => {
    // Expand out of Mini HUD so the full searchable command list has room
    if (miniMode) {
      setMiniModeState(false);
      setMiniMode(false).catch(() => {});
    }
    setPaletteOpen(true);
  }, [miniMode]);

  // Adjust Mini HUD height automatically if DeepSeek/OpenRouter live providers appear/disappear
  useEffect(() => {
    if (!miniMode) return;
    setMiniMode(true, computeMiniHeight(data.providers.length)).catch(() => {});
  }, [computeMiniHeight, data.providers.length, miniMode]);

  const handleFocusManualService = useCallback((id: string) => {
    if (miniMode) {
      setMiniModeState(false);
      setMiniMode(false).catch(() => {});
    }
    setTab("manual");
    setFocusedManualId(id);
  }, [miniMode]);

  const handleSetTheme = useCallback(
    async (theme: ThemeMode) => {
      await handleUpdateSettings({ ...data.settings, theme });
      reportSuccess(`Theme switched to ${theme}`);
    },
    [data.settings, handleUpdateSettings, reportSuccess],
  );

  const handleToggleNotifications = useCallback(async () => {
    const next = !data.settings.notificationsEnabled;
    await handleUpdateSettings({
      ...data.settings,
      notificationsEnabled: next,
    });
    reportSuccess(next ? "Notifications enabled" : "Notifications paused");
  }, [data.settings, handleUpdateSettings, reportSuccess]);

  const handleToggleSound = useCallback(async () => {
    const next = !data.settings.notificationSoundEnabled;
    await handleUpdateSettings({
      ...data.settings,
      notificationSoundEnabled: next,
    });
    reportSuccess(next ? "Alert sounds unmuted" : "Alert sounds muted");
  }, [data.settings, handleUpdateSettings, reportSuccess]);

  const handleCopyFleetStatus = useCallback(async () => {
    const text = buildFleetStatusReport(data.providers, data.manualServices);
    try {
      await navigator.clipboard.writeText(text);
      reportSuccess("Fleet status copied to clipboard");
    } catch {
      reportError("Could not access clipboard");
    }
  }, [data.manualServices, data.providers, reportError, reportSuccess]);

  // Keyboard-first navigation: Ctrl/Cmd+K command palette, Esc hides flyout,
  // Cmd/Ctrl+1/2/3/, switches tabs, Cmd/Ctrl+R refreshes, Cmd/Ctrl+P pins,
  // Cmd/Ctrl+Shift+C copies fleet report, and 1/2/3/0 focuses providers on Live tab
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      const tag = (e.target as HTMLElement | null)?.tagName;
      const inEditable =
        tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";

      const mod = isMac ? e.metaKey : e.ctrlKey;
      if (mod && !e.altKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        if (paletteOpen) {
          setPaletteOpen(false);
        } else {
          openCommandPalette();
        }
        return;
      }

      if (paletteOpen) return;

      if (e.key === "Escape") {
        if (inEditable) return;
        hideWindow().catch(() => {});
        return;
      }

      if (mod && !e.altKey) {
        if (e.key === "1") {
          e.preventDefault();
          setTab("live");
          return;
        }
        if (e.key === "2") {
          e.preventDefault();
          setTab("manual");
          return;
        }
        if (e.key === "3" || e.key === ",") {
          e.preventDefault();
          setTab("settings");
          return;
        }
        if (e.key.toLowerCase() === "r") {
          e.preventDefault();
          handleRefresh();
          return;
        }
        if (e.key.toLowerCase() === "p") {
          e.preventDefault();
          handleTogglePin();
          return;
        }
        if (e.key.toLowerCase() === "m") {
          e.preventDefault();
          handleToggleMiniMode();
          return;
        }
        if (e.shiftKey && e.key.toLowerCase() === "c") {
          e.preventDefault();
          handleCopyFleetStatus();
          return;
        }
      }

      if (
        !mod &&
        !e.altKey &&
        !e.ctrlKey &&
        !e.metaKey &&
        !inEditable &&
        tab === "live"
      ) {
        if (e.key === "0") {
          setProviderFilterId("all");
        } else if (e.key >= "1" && e.key <= "5") {
          const idx = Number(e.key) - 1;
          const target = data.providers[idx];
          if (target) {
            setProviderFilterId((prev) =>
              prev === target.id ? "all" : target.id,
            );
          }
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    data.providers,
    handleCopyFleetStatus,
    handleRefresh,
    handleToggleMiniMode,
    handleTogglePin,
    isMac,
    openCommandPalette,
    paletteOpen,
    tab,
  ]);

  const handleToggleAutostart = useCallback(
    (enabled: boolean) => runPayloadAction(() => setAutostart(enabled)),
    [runPayloadAction],
  );

  const handleToggleClaudeBridge = useCallback(
    (enabled: boolean) => runPayloadAction(() => setClaudeBridge(enabled)),
    [runPayloadAction],
  );

  const handleUpsertManual = useCallback(
    (input: ManualServiceInput) =>
      runPayloadAction(() => upsertManualService(input)),
    [runPayloadAction],
  );

  const handleUpdateManualVal = useCallback(
    (id: string, value: number) =>
      runPayloadAction(() => updateManualServiceValue(id, value)),
    [runPayloadAction],
  );

  const handleReorderManual = useCallback(
    (orderedIds: string[]) =>
      runPayloadAction(() => reorderManualServices(orderedIds)),
    [runPayloadAction],
  );

  const handleDeleteManual = useCallback(
    async (svc: ManualService, index: number) => {
      await runPayloadAction(() => deleteManualService(svc.id));
      setDeletedUndo({ svc, index });
    },
    [runPayloadAction],
  );

  const handleUndoDelete = useCallback(async () => {
    if (!deletedUndo) return;
    const { svc: restore, index } = deletedUndo;
    setDeletedUndo(null);
    try {
      const afterCreate = await upsertManualService({
        id: null,
        name: restore.name,
        subtitle: restore.subtitle,
        iconKey: restore.iconKey,
        accentColor: restore.accentColor,
        unit: restore.unit,
        displayMode: restore.displayMode,
        currentValue: restore.currentValue,
        maxValue: restore.maxValue,
        resetLabel: restore.resetLabel,
        resetAt: restore.resetAt,
        remindBeforeReset: restore.remindBeforeReset,
        reminderLeadHours: restore.reminderLeadHours ?? 24,
        dashboardUrl: restore.dashboardUrl ?? null,
        staleCheckinDays: restore.staleCheckinDays ?? null,
        autoRenewPrompt: restore.autoRenewPrompt ?? true,
        notes: restore.notes,
        alertBelowPct: restore.alertBelowPct,
      });
      // Re-insert restored item at its original slot if it wasn't at the end
      const created =
        afterCreate.manualServices[afterCreate.manualServices.length - 1];
      if (
        created &&
        index >= 0 &&
        index < afterCreate.manualServices.length - 1
      ) {
        const ids = afterCreate.manualServices
          .map((s) => s.id)
          .filter((id) => id !== created.id);
        ids.splice(index, 0, created.id);
        const reordered = await reorderManualServices(ids);
        applyPayload(reordered);
      } else {
        applyPayload(afterCreate);
      }
      reportSuccess(`Restored ${restore.name}`);
    } catch (err) {
      reportError(err);
    }
  }, [applyPayload, deletedUndo, reportError, reportSuccess]);

  const handleClearHistory = useCallback(
    () => runPayloadAction(() => clearUsageHistory()),
    [runPayloadAction],
  );

  const handleExportBackup = useCallback(async () => {
    try {
      return await exportBackupJson();
    } catch (err) {
      reportError(err);
      return null;
    }
  }, [reportError]);

  const handleSaveBackupFile = useCallback(async () => {
    try {
      return await exportBackupToDownloads();
    } catch (err) {
      reportError(err);
      return null;
    }
  }, [reportError]);

  const handleImportBackup = useCallback(
    async (jsonText: string) => {
      try {
        const payload = await importBackupJson(jsonText);
        applyPayload(payload);
        return true;
      } catch (err) {
        reportError(err);
        return false;
      }
    },
    [applyPayload, reportError],
  );

  const handlePlayTestSound = useCallback(
    async (options?: {
      style?: NotificationSoundStyle;
      volume?: number;
      cue?: "test" | "reset" | "urgent" | "warn" | "critical";
    }) => {
      try {
        await playTestSound(options);
      } catch (err) {
        reportError(err);
      }
    },
    [reportError],
  );

  const handleSendTestAlert = useCallback(
    async (kind?: "default" | "reset") => {
      try {
        await sendTestNotification(kind);
      } catch (err) {
        reportError(err);
      }
    },
    [reportError],
  );

  const isHealthy = data.providers.some((p) => p.status === "ok");

  // Combined fleet readiness spectrum bar + Gen-Z vibe badge
  // Excludes synthetic `prepaid` API ref-scale buckets so low USD doesn't falsely flag LOW FUEL
  const fleetSpectrum = useMemo(() => {
    const activeFracs = data.providers
      .filter((p) => p.status === "ok")
      .flatMap((p) => p.groups)
      .flatMap((g) => g.buckets)
      .filter((b) => !b.expired && b.window !== "prepaid")
      .map((b) => Math.max(0, Math.min(1, b.remainingFraction)));
    const hasExpiring =
      data.settings.notificationsEnabled &&
      data.settings.resetRemindersEnabled &&
      data.expiringQuotas.length > 0;
    if (activeFracs.length === 0) {
      return {
        ratio: isHealthy ? 1 : 0,
        color: isHealthy ? "#06b6d4" : "#ef4444",
        vibe: isHealthy ? "READY" : "OFFLINE",
        tone: isHealthy ? "is-cyan" : "is-red",
      };
    }
    const avg = activeFracs.reduce((s, v) => s + v, 0) / activeFracs.length;
    const min = activeFracs.reduce((m, v) => Math.min(m, v), 1);
    if (min < 0.2) {
      return { ratio: avg, color: "#ef4444", vibe: "LOW FUEL", tone: "is-red" };
    }
    if (hasExpiring) {
      return {
        ratio: avg,
        color: "#f59e0b",
        vibe: "USE CREDITS",
        tone: "is-amber",
      };
    }
    if (avg >= 0.75) {
      return {
        ratio: avg,
        color: "#10b981",
        vibe: "LOCKED IN",
        tone: "is-emerald",
      };
    }
    return {
      ratio: avg,
      color: getHealthColor(min),
      vibe: "COOKING",
      tone: "is-cyan",
    };
  }, [
    data.expiringQuotas.length,
    data.providers,
    data.settings.notificationsEnabled,
    data.settings.resetRemindersEnabled,
    isHealthy,
  ]);

  const tabIdx = tab === "live" ? 0 : tab === "manual" ? 1 : 2;

  return (
    <div
      ref={shellRef}
      className={`app-shell is-revealing ${windowVisible ? "" : "is-window-hidden"} ${miniMode ? "is-mini-mode" : ""}`}
    >
      <div
        className="fleet-spectrum-bar"
        aria-hidden="true"
        title="Combined fleet readiness"
      >
        <span
          className="fleet-spectrum-fill"
          style={{
            width: `${Math.max(4, Math.round(fleetSpectrum.ratio * 100))}%`,
            backgroundColor: fleetSpectrum.color,
          }}
        />
      </div>
      <div className="ambient-glow" aria-hidden="true" />

      <header className="top-bar" data-tauri-drag-region>
        <div className="brand-block" data-tauri-drag-region>
          <div className="brand-emblem">
            <span className={`brand-pulse ${isHealthy ? "is-ok" : "is-warn"}`} />
          </div>
          <div data-tauri-drag-region>
            <div className="brand-title-row" data-tauri-drag-region>
              <h1 data-tauri-drag-region>AI ARSENAL</h1>
              <span className={`vibe-pill ${fleetSpectrum.tone}`}>
                {fleetSpectrum.vibe}
              </span>
            </div>
            <span className="brand-sync" data-tauri-drag-region>
              <RelativeTimeText isoTime={data.lastPollAt} prefix="Synced " />
            </span>
          </div>
        </div>

        <div className="top-actions">
          <button
            type="button"
            className="chrome-btn"
            onClick={openCommandPalette}
            title={isMac ? "Command Palette (⌘K)" : "Command Palette (Ctrl+K)"}
          >
            <Command size={13} />
          </button>
          <button
            type="button"
            className={`chrome-btn ${miniMode ? "is-active-soft" : ""}`}
            onClick={handleToggleMiniMode}
            title={
              miniMode
                ? isMac
                  ? "Expand to Full HUD (⌘M)"
                  : "Expand to Full HUD (Ctrl+M)"
                : isMac
                  ? "Compact Mini HUD (⌘M)"
                  : "Compact Mini HUD (Ctrl+M)"
            }
          >
            {miniMode ? <Maximize2 size={13} /> : <Minimize2 size={13} />}
          </button>
          {!miniMode && tab === "live" && (
            <button
              type="button"
              className={`chrome-btn ${hudDensity === "bento" ? "is-active-soft" : ""}`}
              onClick={toggleHudDensity}
              title={
                hudDensity === "bento"
                  ? "Switch to Detailed HUD view"
                  : "Switch to Compact Bento HUD view"
              }
            >
              {hudDensity === "bento" ? (
                <Rows3 size={13} />
              ) : (
                <LayoutGrid size={13} />
              )}
            </button>
          )}
          <button
            type="button"
            className="chrome-btn"
            onClick={handleRefresh}
            disabled={refreshing}
            title={isMac ? "Refresh now (⌘R)" : "Refresh now (Ctrl+R)"}
          >
            <RefreshCw size={13} className={refreshing ? "spin" : ""} />
          </button>
          <button
            type="button"
            className={`chrome-btn ${data.settings.pinWindow ? "is-pinned" : ""}`}
            onClick={handleTogglePin}
            title={
              data.settings.pinWindow
                ? isMac
                  ? "Unpin window (⌘P)"
                  : "Unpin window (Ctrl+P)"
                : isMac
                  ? "Pin flyout open (⌘P)"
                  : "Pin flyout open (Ctrl+P)"
            }
          >
            {data.settings.pinWindow ? <Pin size={13} /> : <PinOff size={13} />}
          </button>
          <button
            type="button"
            className="chrome-btn"
            onClick={() => hideWindow()}
            title={
              isMac
                ? "Hide to menu bar (Esc)"
                : "Minimize to system tray (Esc)"
            }
          >
            <Minus size={14} />
          </button>
        </div>
      </header>

      {!miniMode && (
        <nav
          className="nav-tabs"
          aria-label="AI Arsenal sections"
          style={{ "--active-tab-idx": tabIdx } as React.CSSProperties}
        >
          <span className="nav-tab-glider" aria-hidden="true" />
          <button
            type="button"
            className={`nav-tab ${tab === "live" ? "is-active" : ""}`}
            onClick={() => setTab("live")}
            title={isMac ? "Live Quota (⌘1)" : "Live Quota (Ctrl+1)"}
          >
            <Activity size={13} />
            <span>Live Quota</span>
          </button>
          <button
            type="button"
            className={`nav-tab ${tab === "manual" ? "is-active" : ""}`}
            onClick={() => setTab("manual")}
            title={isMac ? "AI Credit Vault (⌘2)" : "AI Credit Vault (Ctrl+2)"}
          >
            <SlidersHorizontal size={13} />
            <span>My Arsenal</span>
            {data.manualServices.length > 0 && (
              <span className="tab-count">{data.manualServices.length}</span>
            )}
          </button>
          <button
            type="button"
            className={`nav-tab ${tab === "settings" ? "is-active" : ""}`}
            onClick={() => setTab("settings")}
            title={isMac ? "Settings (⌘,)" : "Settings (Ctrl+3)"}
          >
            <Settings size={13} />
            <span>Settings</span>
          </button>
        </nav>
      )}

      {errorToast && (
        <div className="error-toast" role="alert">
          <AlertCircle size={13} />
          <span>{errorToast}</span>
          <button
            type="button"
            className="icon-ghost-btn"
            onClick={() => setErrorToast(null)}
            aria-label="Dismiss error"
          >
            <X size={12} />
          </button>
        </div>
      )}

      {successToast && (
        <div className="success-toast" role="status">
          <CheckCircle2 size={13} />
          <span>{successToast}</span>
          <button
            type="button"
            className="icon-ghost-btn"
            onClick={() => setSuccessToast(null)}
            aria-label="Dismiss notice"
          >
            <X size={12} />
          </button>
        </div>
      )}

      {deletedUndo && (
        <div className="undo-toast" role="status">
          <span>Removed {deletedUndo.svc.name}</span>
          <button
            type="button"
            className="undo-toast-btn"
            onClick={handleUndoDelete}
          >
            <RotateCcw size={11} />
            <span>Undo</span>
          </button>
          <button
            type="button"
            className="icon-ghost-btn"
            onClick={() => setDeletedUndo(null)}
            aria-label="Dismiss undo"
          >
            <X size={12} />
          </button>
        </div>
      )}

      <main className="main-scroll">
        {(miniMode || tab === "live") && (
          <LiveProvidersTab
            providers={data.providers}
            manualServices={data.manualServices}
            burnRates={data.burnRates}
            expiringQuotas={data.expiringQuotas}
            resetWatchActive={
              data.settings.notificationsEnabled &&
              data.settings.resetRemindersEnabled
            }
            claudeBridgeInstalled={data.claudeBridgeInstalled}
            refreshing={refreshing}
            density={hudDensity}
            miniMode={miniMode}
            filterId={providerFilterId}
            onFilterChange={setProviderFilterId}
            onRefresh={handleRefresh}
            onToggleClaudeBridge={handleToggleClaudeBridge}
            onJumpToManual={() => {
              if (miniMode) {
                setMiniModeState(false);
                setMiniMode(false).catch(() => {});
              }
              setTab("manual");
            }}
          />
        )}

        {!miniMode && tab === "manual" && (
          <ManualServicesTab
            services={data.manualServices}
            focusedServiceId={focusedManualId}
            onClearFocusedService={() => setFocusedManualId(null)}
            onUpsert={handleUpsertManual}
            onUpdateValue={handleUpdateManualVal}
            onReorder={handleReorderManual}
            onDelete={handleDeleteManual}
          />
        )}

        {!miniMode && tab === "settings" && (
          <SettingsTab
            settings={data.settings}
            autostartEnabled={data.autostartEnabled}
            claudeBridgeInstalled={data.claudeBridgeInstalled}
            cliDiagnostics={data.cliDiagnostics}
            rescanning={refreshing}
            onUpdateSettings={handleUpdateSettings}
            onPreviewTheme={setPreviewTheme}
            onToggleAutostart={handleToggleAutostart}
            onToggleClaudeBridge={handleToggleClaudeBridge}
            onRescanClis={handleRefresh}
            onPlayTestSound={handlePlayTestSound}
            onSendTestAlert={handleSendTestAlert}
            onSaveBackupFile={handleSaveBackupFile}
            onCopyBackupJson={handleExportBackup}
            onImportBackup={handleImportBackup}
            onNotify={reportSuccess}
            onClearHistory={handleClearHistory}
            onQuit={quitApp}
          />
        )}
      </main>

      {!miniMode && (
        <footer className="hud-footer">
          <button
            type="button"
            className="hud-footer-cmd"
            onClick={() => setPaletteOpen(true)}
            title="Open Command Palette"
          >
            <kbd>{isMac ? "⌘K" : "Ctrl+K"}</kbd>
            <span>Commands</span>
          </button>
          <span className="hud-footer-hints">
            <button
              type="button"
              className="hud-footer-copy"
              onClick={handleCopyFleetStatus}
              title={
                isMac
                  ? "Copy fleet status snapshot (⌘⇧C)"
                  : "Copy fleet status snapshot (Ctrl+Shift+C)"
              }
            >
              <ClipboardCopy size={10} />
              <span>Copy</span>
            </button>
            <span className="hud-footer-dot">·</span>
            <kbd>{isMac ? "⌘M" : "Ctrl+M"}</kbd> Mini
            <span className="hud-footer-dot">·</span>
            <kbd>Esc</kbd> Hide
          </span>
        </footer>
      )}

      <CommandPalette
        open={paletteOpen}
        isMac={isMac}
        providers={data.providers}
        manualServices={data.manualServices}
        settings={data.settings}
        hudDensity={hudDensity}
        miniMode={miniMode}
        onClose={() => setPaletteOpen(false)}
        onSelectTab={(nextTab) => {
          if (miniMode) {
            setMiniModeState(false);
            setMiniMode(false).catch(() => {});
          }
          setTab(nextTab);
        }}
        onFocusProvider={setProviderFilterId}
        onFocusManualService={handleFocusManualService}
        onToggleDensity={toggleHudDensity}
        onToggleMiniMode={handleToggleMiniMode}
        onRefresh={handleRefresh}
        onTogglePin={handleTogglePin}
        onCopyFleetStatus={handleCopyFleetStatus}
        onSetTheme={handleSetTheme}
        onPreviewTheme={setPreviewTheme}
        onToggleNotifications={handleToggleNotifications}
        onToggleSound={handleToggleSound}
      />
    </div>
  );
};
