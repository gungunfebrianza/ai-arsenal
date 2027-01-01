import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  Activity,
  AlertCircle,
  CheckCircle2,
  LayoutGrid,
  Minus,
  Pin,
  PinOff,
  RefreshCw,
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
  patchSettings,
  playTestSound,
  quitApp,
  refreshNow,
  reorderManualServices,
  sendTestNotification,
  setAutostart,
  setClaudeBridge,
  updateManualServiceValue,
  upsertManualService,
} from "./api";
import type {
  AppSettings,
  DashboardPayload,
  ManualServiceInput,
  NotificationSoundStyle,
} from "./types";
import {
  RelativeTimeText,
  setNativeWindowVisible,
} from "./components/ClockText";
import {
  LiveProvidersTab,
  type HudDensity,
} from "./components/LiveProvidersTab";
import { ManualServicesTab } from "./components/ManualServicesTab";
import { SettingsTab } from "./components/SettingsTab";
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

  // Sync theme token to root element (with live system media query support)
  useEffect(() => {
    const mode = data.settings.theme ?? "obsidian";
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const apply = () => {
      const resolved =
        mode === "system" ? (mq.matches ? "light" : "obsidian") : mode;
      document.documentElement.dataset.theme = resolved;
    };
    apply();
    if (mode === "system") {
      mq.addEventListener("change", apply);
      return () => mq.removeEventListener("change", apply);
    }
  }, [data.settings.theme]);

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
        if (!disposed) setNativeWindowVisible(visible);
      })
      .catch(() => {});

    onVisibilityChanged((visible) => {
      if (disposed) return;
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

  /** Runs an IPC action; resolves `true` on success, `false` after reporting the error. */
  const runPayloadAction = useCallback(
    async (action: () => Promise<DashboardPayload>): Promise<boolean> => {
      try {
        const payload = await action();
        applyPayload(payload);
        return true;
      } catch (err) {
        reportError(err);
        return false;
      }
    },
    [applyPayload, reportError],
  );

  const handleRefresh = useCallback(async (): Promise<boolean> => {
    setRefreshing(true);
    try {
      const payload = await refreshNow();
      applyPayload(payload);
      return true;
    } catch (err) {
      reportError(err);
      return false;
    } finally {
      setRefreshing(false);
    }
  }, [applyPayload, reportError]);

  const handlePatchSettings = useCallback(
    (patch: Partial<AppSettings>) =>
      runPayloadAction(() => patchSettings(patch)),
    [runPayloadAction],
  );

  const handleTogglePin = useCallback(
    () => handlePatchSettings({ pinWindow: !data.settings.pinWindow }),
    [data.settings.pinWindow, handlePatchSettings],
  );

  // Keyboard-first navigation: Esc hides flyout, Cmd/Ctrl+1/2/3/, switches tabs,
  // Cmd/Ctrl+R refreshes, Cmd/Ctrl+P pins, and 1/2/3/0 focuses providers on Live tab
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      const tag = (e.target as HTMLElement | null)?.tagName;
      const inEditable =
        tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";

      if (e.key === "Escape") {
        if (inEditable) return;
        hideWindow().catch(() => {});
        return;
      }

      const mod = isMac ? e.metaKey : e.ctrlKey;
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
        } else if (e.key === "1" || e.key === "2" || e.key === "3") {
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
  }, [data.providers, handleRefresh, handleTogglePin, isMac, tab]);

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
    (id: string) => runPayloadAction(() => deleteManualService(id)),
    [runPayloadAction],
  );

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
    }): Promise<boolean> => {
      try {
        await playTestSound(options);
        return true;
      } catch (err) {
        reportError(err);
        return false;
      }
    },
    [reportError],
  );

  const handleSendTestAlert = useCallback(
    async (kind?: "default" | "reset"): Promise<boolean> => {
      try {
        await sendTestNotification(kind);
        return true;
      } catch (err) {
        reportError(err);
        return false;
      }
    },
    [reportError],
  );

  const isHealthy = data.providers.some((p) => p.status === "ok");

  return (
    <div ref={shellRef} className="app-shell is-revealing">
      <div className="ambient-glow" aria-hidden="true" />

      <header className="top-bar" data-tauri-drag-region>
        <div className="brand-block" data-tauri-drag-region>
          <div className="brand-emblem">
            <span className={`brand-pulse ${isHealthy ? "is-ok" : "is-warn"}`} />
          </div>
          <div data-tauri-drag-region>
            <h1 data-tauri-drag-region>AI ARSENAL</h1>
            <span className="brand-sync" data-tauri-drag-region>
              <RelativeTimeText isoTime={data.lastPollAt} prefix="Synced " />
            </span>
          </div>
        </div>

        <div className="top-actions">
          {tab === "live" && (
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

      <nav className="nav-tabs" aria-label="AI Arsenal sections">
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
          title={isMac ? "My Arsenal (⌘2)" : "My Arsenal (Ctrl+2)"}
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

      <main className="main-scroll">
        {tab === "live" && (
          <LiveProvidersTab
            providers={data.providers}
            burnRates={data.burnRates}
            expiringQuotas={data.expiringQuotas}
            resetWatchActive={
              data.settings.notificationsEnabled &&
              data.settings.resetRemindersEnabled
            }
            claudeBridgeInstalled={data.claudeBridgeInstalled}
            refreshing={refreshing}
            density={hudDensity}
            filterId={providerFilterId}
            onFilterChange={setProviderFilterId}
            onRefresh={handleRefresh}
            onToggleClaudeBridge={handleToggleClaudeBridge}
            onJumpToManual={() => setTab("manual")}
          />
        )}

        {tab === "manual" && (
          <ManualServicesTab
            services={data.manualServices}
            onUpsert={handleUpsertManual}
            onUpdateValue={handleUpdateManualVal}
            onReorder={handleReorderManual}
            onDelete={handleDeleteManual}
          />
        )}

        {tab === "settings" && (
          <SettingsTab
            settings={data.settings}
            autostartEnabled={data.autostartEnabled}
            claudeBridgeInstalled={data.claudeBridgeInstalled}
            cliDiagnostics={data.cliDiagnostics}
            rescanning={refreshing}
            onPatchSettings={handlePatchSettings}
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
    </div>
  );
};
