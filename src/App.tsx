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
  RotateCcw,
  Rows3,
  Settings,
  SlidersHorizontal,
  X,
} from "lucide-react";
import {
  browseBackupJson,
  browseCliPath,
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
  refreshProvider,
  reorderManualServices,
  restoreManualService,
  restoreUsageHistory,
  sendTestNotification,
  setAutostart,
  setClaudeBridge,
  setManualApiKey,
  snoozeAlerts,
  syncManualServiceNow,
  updateManualServiceValue,
  updateSettings,
  upsertManualService,
  validateCliPath,
} from "./api";
import type {
  AppSettings,
  DashboardPayload,
  ManualService,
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
import {
  SettingsTab,
  type SettingsSection,
} from "./components/SettingsTab";
import { isMacOS } from "./utils/platform";

type ActiveTab = "live" | "manual" | "settings";

interface ToastState {
  kind: "error" | "success";
  message: string;
  undoLabel?: string;
  onUndo?: () => void;
}

const DEFAULT_SETTINGS: AppSettings = {
  pollIntervalSecs: 60,
  notificationsEnabled: true,
  notificationSoundEnabled: true,
  notificationSoundStyle: "chime",
  notificationSoundVolume: 75,
  resetRemindersEnabled: true,
  resetReminderMinRemainingPct: 1,
  quietHoursEnabled: false,
  quietHoursStart: 23,
  quietHoursEnd: 8,
  snoozeUntil: null,
  warnThresholdPct: 20,
  criticalThresholdPct: 10,
  trayMetric: "lowest_all",
  menuBarDisplayMode: "lowest_pct",
  windowHeightPreset: "standard",
  smartPollingEnabled: false,
  hiddenProviders: [],
  providerOrder: ["antigravity", "codex", "claude"],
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
  const [settingsSection, setSettingsSection] =
    useState<SettingsSection>("general");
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
  const [refreshingProviderId, setRefreshingProviderId] = useState<
    string | null
  >(null);
  const [toast, setToast] = useState<ToastState | null>(null);
  const shellRef = useRef<HTMLDivElement>(null);
  const mainScrollRef = useRef<HTMLElement>(null);
  const refreshingRef = useRef(false);
  refreshingRef.current = refreshing;
  const pendingSettingsCountRef = useRef(0);
  const isMac = isMacOS();

  useEffect(() => {
    document.documentElement.classList.toggle("is-macos", isMac);
    const hasTauri = Boolean(
      (window as unknown as { __TAURI_INTERNALS__?: unknown })
        .__TAURI_INTERNALS__,
    );
    document.documentElement.classList.toggle("is-tauri", hasTauri);
  }, [isMac]);

  const applyPayload = useCallback(
    (next: DashboardPayload, fromSettingsCommit = false) => {
      setData((prev) => {
        if (next.revision < prev.revision) return prev;
        if (next.revision > 0 && next.revision === prev.revision) return prev;
        // Prevent background poll events from flickering stale settings while an
        // optimistic settings save is still in flight.
        if (!fromSettingsCommit && pendingSettingsCountRef.current > 0) {
          return { ...next, settings: prev.settings };
        }
        return next;
      });
    },
    [],
  );

  const reportError = useCallback((err: unknown) => {
    setToast({ kind: "error", message: formatIpcError(err) });
  }, []);

  const reportSuccess = useCallback(
    (msg: string, undo?: { label: string; onUndo: () => void }) => {
      setToast({
        kind: "success",
        message: msg,
        undoLabel: undo?.label,
        onUndo: undo?.onUndo,
      });
    },
    [],
  );

  useEffect(() => {
    if (!toast) return;
    const ms = toast.onUndo ? 5500 : toast.kind === "error" ? 5000 : 3400;
    const t = window.setTimeout(() => setToast(null), ms);
    return () => window.clearTimeout(t);
  }, [toast]);

  // Reset scroll position when switching primary tabs
  const switchTab = useCallback((next: ActiveTab) => {
    setTab(next);
    if (mainScrollRef.current) {
      mainScrollRef.current.scrollTop = 0;
    }
  }, []);

  const handleSettingsSectionChange = useCallback((next: SettingsSection) => {
    setSettingsSection(next);
    if (mainScrollRef.current) {
      mainScrollRef.current.scrollTop = 0;
    }
  }, []);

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

  const runPayloadAction = useCallback(
    async (action: () => Promise<DashboardPayload>) => {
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

  const handleRefresh = useCallback(async () => {
    if (refreshingRef.current) return;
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

  const handleRefreshProvider = useCallback(
    async (providerId: string) => {
      if (refreshingRef.current || refreshingProviderId === providerId) return;
      setRefreshingProviderId(providerId);
      try {
        const payload = await refreshProvider(providerId);
        applyPayload(payload);
      } catch (err) {
        reportError(err);
      } finally {
        setRefreshingProviderId((cur) => (cur === providerId ? null : cur));
      }
    },
    [applyPayload, refreshingProviderId, reportError],
  );

  // Optimistic settings update: apply immediately in UI, protect against mid-flight
  // background poll overwrites, and resync from backend on IPC error.
  const handleUpdateSettings = useCallback(
    async (next: AppSettings) => {
      pendingSettingsCountRef.current += 1;
      setData((prev) => ({ ...prev, settings: next }));
      try {
        const payload = await updateSettings(next);
        pendingSettingsCountRef.current = Math.max(
          0,
          pendingSettingsCountRef.current - 1,
        );
        if (pendingSettingsCountRef.current === 0) {
          applyPayload(payload, true);
        }
      } catch (err) {
        pendingSettingsCountRef.current = Math.max(
          0,
          pendingSettingsCountRef.current - 1,
        );
        reportError(err);
        // Re-fetch authoritative backend state on error so concurrent edits never corrupt rollback
        getDashboardState()
          .then((fresh) => {
            if (pendingSettingsCountRef.current === 0) {
              setData(fresh);
            }
          })
          .catch(() => {});
      }
    },
    [applyPayload, reportError],
  );

  const handleTogglePin = useCallback(async () => {
    await handleUpdateSettings({
      ...data.settings,
      pinWindow: !data.settings.pinWindow,
    });
  }, [data.settings, handleUpdateSettings]);

  const handleHideProvider = useCallback(
    async (providerId: string) => {
      const current = data.settings.hiddenProviders ?? [];
      if (current.includes(providerId)) return;
      const totalKnown = Math.max(
        1,
        data.settings.providerOrder?.length || data.providers.length || 3,
      );
      if (totalKnown - current.length <= 1) {
        reportError("Keep at least one live provider enabled.");
        return;
      }
      await handleUpdateSettings({
        ...data.settings,
        hiddenProviders: [...current, providerId],
      });
      reportSuccess("Provider hidden (re-enable in Settings → CLIs & Data)");
    },
    [
      data.providers.length,
      data.settings,
      handleUpdateSettings,
      reportError,
      reportSuccess,
    ],
  );

  // Keyboard-first navigation: Esc hides flyout, Cmd/Ctrl+1/2/3/, switches tabs,
  // Cmd/Ctrl+R refreshes (guarded), Cmd/Ctrl+P pins, and 1/2/3/0 focuses providers on Live tab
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
          switchTab("live");
          return;
        }
        if (e.key === "2") {
          e.preventDefault();
          switchTab("manual");
          return;
        }
        if (e.key === "3" || e.key === ",") {
          e.preventDefault();
          switchTab("settings");
          return;
        }
        if (e.key.toLowerCase() === "r") {
          e.preventDefault();
          if (!refreshingRef.current) handleRefresh();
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
  }, [data.providers, handleRefresh, handleTogglePin, isMac, switchTab, tab]);

  const handleToggleAutostart = useCallback(
    async (enabled: boolean) => {
      setData((prev) => ({ ...prev, autostartEnabled: enabled }));
      const ok = await runPayloadAction(() => setAutostart(enabled));
      if (!ok) {
        setData((prev) => ({ ...prev, autostartEnabled: !enabled }));
      }
    },
    [runPayloadAction],
  );

  const handleToggleClaudeBridge = useCallback(
    async (enabled: boolean) => {
      setData((prev) => ({ ...prev, claudeBridgeInstalled: enabled }));
      const ok = await runPayloadAction(() => setClaudeBridge(enabled));
      if (!ok) {
        setData((prev) => ({ ...prev, claudeBridgeInstalled: !enabled }));
      }
    },
    [runPayloadAction],
  );

  const handleSnoozeAlerts = useCallback(
    async (hours: number | null) => {
      await runPayloadAction(() => snoozeAlerts(hours));
    },
    [runPayloadAction],
  );

  const handleUpsertManual = useCallback(
    async (input: ManualServiceInput) => {
      await runPayloadAction(() => upsertManualService(input));
    },
    [runPayloadAction],
  );

  const handleUpdateManualVal = useCallback(
    async (id: string, value: number) => {
      await runPayloadAction(() => updateManualServiceValue(id, value));
    },
    [runPayloadAction],
  );

  const handleReorderManual = useCallback(
    async (orderedIds: string[]) => {
      // Optimistic reorder for zero-latency drag & drop
      let snapshot: ManualService[] = [];
      setData((prev) => {
        snapshot = prev.manualServices;
        const map = new Map(prev.manualServices.map((m) => [m.id, m]));
        const next = orderedIds
          .map((id) => map.get(id))
          .filter((x): x is ManualService => Boolean(x));
        return { ...prev, manualServices: next };
      });
      const ok = await runPayloadAction(() =>
        reorderManualServices(orderedIds),
      );
      if (!ok) {
        setData((prev) => ({ ...prev, manualServices: snapshot }));
      }
    },
    [runPayloadAction],
  );

  const handleDeleteManual = useCallback(
    async (svc: ManualService, index: number) => {
      // Optimistic delete with rollback on failure and 5.5s Undo toast on success
      let prevServices: ManualService[] = [];
      setData((prev) => {
        prevServices = prev.manualServices;
        return {
          ...prev,
          manualServices: prev.manualServices.filter((m) => m.id !== svc.id),
        };
      });
      const ok = await runPayloadAction(() => deleteManualService(svc.id));
      if (!ok) {
        setData((prev) => ({ ...prev, manualServices: prevServices }));
        return;
      }
      reportSuccess(`Deleted "${svc.name}"`, {
        label: "Undo",
        onUndo: () => {
          setToast(null);
          runPayloadAction(() => restoreManualService(svc, index)).then(
            (restored) => {
              if (restored) reportSuccess(`Restored "${svc.name}"`);
            },
          );
        },
      });
    },
    [reportSuccess, runPayloadAction],
  );

  const handleSetManualApiKey = useCallback(
    async (serviceId: string, apiKey: string) => {
      const ok = await runPayloadAction(() =>
        setManualApiKey(serviceId, apiKey),
      );
      if (ok) {
        reportSuccess(
          apiKey.trim()
            ? "API key stored securely & synced"
            : "API key removed from Keychain",
        );
      }
    },
    [reportSuccess, runPayloadAction],
  );

  const handleSyncManualService = useCallback(
    async (serviceId: string) => {
      const ok = await runPayloadAction(() => syncManualServiceNow(serviceId));
      if (ok) reportSuccess("Balance synced");
    },
    [reportSuccess, runPayloadAction],
  );

  const handleClearHistory = useCallback(async () => {
    const ok = await runPayloadAction(() => clearUsageHistory());
    if (ok) {
      reportSuccess("Burn-rate history cleared", {
        label: "Undo",
        onUndo: () => {
          setToast(null);
          runPayloadAction(() => restoreUsageHistory()).then((restored) => {
            if (restored) reportSuccess("Burn-rate history restored");
          });
        },
      });
    }
  }, [reportSuccess, runPayloadAction]);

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

  const handleCopyText = useCallback(
    async (text: string, label: string) => {
      try {
        await navigator.clipboard.writeText(text);
        reportSuccess(label);
      } catch {
        reportError("Could not access clipboard");
      }
    },
    [reportError, reportSuccess],
  );

  const handleJumpToCliSettings = useCallback(() => {
    setSettingsSection("providers");
    switchTab("settings");
  }, [switchTab]);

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
            title={isMac ? "Refresh all now (⌘R)" : "Refresh all now (Ctrl+R)"}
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
          aria-current={tab === "live" ? "page" : undefined}
          className={`nav-tab ${tab === "live" ? "is-active" : ""}`}
          onClick={() => switchTab("live")}
          title={isMac ? "Live Quota (⌘1)" : "Live Quota (Ctrl+1)"}
        >
          <Activity size={13} />
          <span>Live Quota</span>
        </button>
        <button
          type="button"
          aria-current={tab === "manual" ? "page" : undefined}
          className={`nav-tab ${tab === "manual" ? "is-active" : ""}`}
          onClick={() => switchTab("manual")}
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
          aria-current={tab === "settings" ? "page" : undefined}
          className={`nav-tab ${tab === "settings" ? "is-active" : ""}`}
          onClick={() => switchTab("settings")}
          title={isMac ? "Settings (⌘,)" : "Settings (Ctrl+3)"}
        >
          <Settings size={13} />
          <span>Settings</span>
        </button>
      </nav>

      {toast && (
        <div
          className={toast.kind === "error" ? "error-toast" : "success-toast"}
          role={toast.kind === "error" ? "alert" : "status"}
        >
          {toast.kind === "error" ? (
            <AlertCircle size={13} className="toast-icon" />
          ) : (
            <CheckCircle2 size={13} className="toast-icon" />
          )}
          <span className="toast-message">{toast.message}</span>
          {toast.onUndo && (
            <button
              type="button"
              className="toast-undo-btn"
              onClick={toast.onUndo}
            >
              <RotateCcw size={10} />
              <span>{toast.undoLabel ?? "Undo"}</span>
            </button>
          )}
          <button
            type="button"
            className="icon-ghost-btn"
            onClick={() => setToast(null)}
            aria-label="Dismiss notification"
          >
            <X size={12} />
          </button>
        </div>
      )}

      <main ref={mainScrollRef} className="main-scroll">
        {tab === "live" && (
          <LiveProvidersTab
            providers={data.providers}
            manualServices={data.manualServices}
            burnRates={data.burnRates}
            expiringQuotas={data.expiringQuotas}
            warnThresholdPct={data.settings.warnThresholdPct}
            criticalThresholdPct={data.settings.criticalThresholdPct}
            resetMinRemainingPct={data.settings.resetReminderMinRemainingPct}
            resetWatchActive={
              data.settings.notificationsEnabled &&
              data.settings.resetRemindersEnabled
            }
            claudeBridgeInstalled={data.claudeBridgeInstalled}
            refreshing={refreshing}
            refreshingProviderId={refreshingProviderId}
            density={hudDensity}
            filterId={providerFilterId}
            onFilterChange={setProviderFilterId}
            onRefreshProvider={handleRefreshProvider}
            onHideProvider={handleHideProvider}
            onToggleClaudeBridge={handleToggleClaudeBridge}
            onJumpToManual={() => switchTab("manual")}
            onJumpToCliSettings={handleJumpToCliSettings}
            onCopyText={handleCopyText}
          />
        )}

        {tab === "manual" && (
          <ManualServicesTab
            services={data.manualServices}
            onUpsert={handleUpsertManual}
            onUpdateValue={handleUpdateManualVal}
            onReorder={handleReorderManual}
            onDelete={handleDeleteManual}
            onSetApiKey={handleSetManualApiKey}
            onSyncService={handleSyncManualService}
          />
        )}

        {tab === "settings" && (
          <SettingsTab
            settings={data.settings}
            providers={data.providers}
            autostartEnabled={data.autostartEnabled}
            claudeBridgeInstalled={data.claudeBridgeInstalled}
            cliDiagnostics={data.cliDiagnostics}
            rescanning={refreshing}
            initialSection={settingsSection}
            onSectionChange={handleSettingsSectionChange}
            onUpdateSettings={handleUpdateSettings}
            onSnoozeAlerts={handleSnoozeAlerts}
            onToggleAutostart={handleToggleAutostart}
            onToggleClaudeBridge={handleToggleClaudeBridge}
            onRescanClis={handleRefresh}
            onValidateCliPath={validateCliPath}
            onBrowseCliPath={browseCliPath}
            onPlayTestSound={handlePlayTestSound}
            onSendTestAlert={handleSendTestAlert}
            onSaveBackupFile={handleSaveBackupFile}
            onCopyBackupJson={handleExportBackup}
            onBrowseBackupJson={browseBackupJson}
            onImportBackup={handleImportBackup}
            onNotify={reportSuccess}
            onError={reportError}
            onClearHistory={handleClearHistory}
            onQuit={quitApp}
          />
        )}
      </main>
    </div>
  );
};
