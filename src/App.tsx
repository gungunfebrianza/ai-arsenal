import React, { useCallback, useEffect, useState } from "react";
import {
  Activity,
  Minus,
  Pin,
  PinOff,
  RefreshCw,
  Settings,
  SlidersHorizontal,
} from "lucide-react";
import {
  clearUsageHistory,
  deleteManualService,
  getDashboardState,
  hideWindow,
  onDashboardUpdated,
  quitApp,
  refreshNow,
  reorderManualServices,
  sendTestNotification,
  setAutostart,
  setClaudeBridge,
  updateManualServiceValue,
  updateSettings,
  upsertManualService,
} from "./api";
import type {
  AppSettings,
  DashboardPayload,
  ManualServiceInput,
} from "./types";
import { RelativeTimeText } from "./components/ClockText";
import { LiveProvidersTab } from "./components/LiveProvidersTab";
import { ManualServicesTab } from "./components/ManualServicesTab";
import { SettingsTab } from "./components/SettingsTab";

type ActiveTab = "live" | "manual" | "settings";

const DEFAULT_SETTINGS: AppSettings = {
  pollIntervalSecs: 60,
  notificationsEnabled: true,
  warnThresholdPct: 20,
  criticalThresholdPct: 10,
  trayMetric: "lowest_all",
  pinWindow: false,
  theme: "obsidian",
  agyPathOverride: null,
  codexPathOverride: null,
};

export const App: React.FC = () => {
  const [tab, setTab] = useState<ActiveTab>("live");
  const [data, setData] = useState<DashboardPayload>({
    providers: [],
    manualServices: [],
    burnRates: [],
    settings: DEFAULT_SETTINGS,
    autostartEnabled: false,
    claudeBridgeInstalled: false,
    lastPollAt: null,
  });
  const [refreshing, setRefreshing] = useState(false);
  const [revealKey, setRevealKey] = useState(0);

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

  // Crisp entrance animation whenever the flyout becomes visible from the tray
  useEffect(() => {
    const onVis = () => {
      if (!document.hidden) {
        setRevealKey((k) => k + 1);
      }
    };
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    getDashboardState()
      .then((payload) => setData(payload))
      .catch(() => {});

    onDashboardUpdated((payload) => {
      setData(payload);
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      unlisten?.();
    };
  }, []);

  const handleRefresh = useCallback(async () => {
    setRefreshing(true);
    try {
      const payload = await refreshNow();
      setData(payload);
    } finally {
      setRefreshing(false);
    }
  }, []);

  const handleUpdateSettings = useCallback(async (next: AppSettings) => {
    const payload = await updateSettings(next);
    setData(payload);
  }, []);

  const handleTogglePin = useCallback(async () => {
    await handleUpdateSettings({
      ...data.settings,
      pinWindow: !data.settings.pinWindow,
    });
  }, [data.settings, handleUpdateSettings]);

  const handleToggleAutostart = useCallback(async (enabled: boolean) => {
    const payload = await setAutostart(enabled);
    setData(payload);
  }, []);

  const handleToggleClaudeBridge = useCallback(async (enabled: boolean) => {
    const payload = await setClaudeBridge(enabled);
    setData(payload);
  }, []);

  const handleUpsertManual = useCallback(async (input: ManualServiceInput) => {
    const payload = await upsertManualService(input);
    setData(payload);
  }, []);

  const handleUpdateManualVal = useCallback(
    async (id: string, value: number) => {
      const payload = await updateManualServiceValue(id, value);
      setData(payload);
    },
    [],
  );

  const handleReorderManual = useCallback(async (orderedIds: string[]) => {
    const payload = await reorderManualServices(orderedIds);
    setData(payload);
  }, []);

  const handleDeleteManual = useCallback(async (id: string) => {
    const payload = await deleteManualService(id);
    setData(payload);
  }, []);

  const handleClearHistory = useCallback(async () => {
    const payload = await clearUsageHistory();
    setData(payload);
  }, []);

  const isHealthy = data.providers.some((p) => p.status === "ok");

  return (
    <div key={revealKey} className="app-shell">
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
          <button
            type="button"
            className="chrome-btn"
            onClick={handleRefresh}
            disabled={refreshing}
            title="Refresh now"
          >
            <RefreshCw size={13} className={refreshing ? "spin" : ""} />
          </button>
          <button
            type="button"
            className={`chrome-btn ${data.settings.pinWindow ? "is-pinned" : ""}`}
            onClick={handleTogglePin}
            title={
              data.settings.pinWindow
                ? "Unpin window (hide on blur)"
                : "Pin flyout window open"
            }
          >
            {data.settings.pinWindow ? <Pin size={13} /> : <PinOff size={13} />}
          </button>
          <button
            type="button"
            className="chrome-btn"
            onClick={() => hideWindow()}
            title="Minimize to system tray"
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
        >
          <Activity size={13} />
          <span>Live Quota</span>
        </button>
        <button
          type="button"
          className={`nav-tab ${tab === "manual" ? "is-active" : ""}`}
          onClick={() => setTab("manual")}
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
        >
          <Settings size={13} />
          <span>Settings</span>
        </button>
      </nav>

      <main className="main-scroll">
        {tab === "live" && (
          <LiveProvidersTab
            providers={data.providers}
            burnRates={data.burnRates}
            claudeBridgeInstalled={data.claudeBridgeInstalled}
            refreshing={refreshing}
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
            onUpdateSettings={handleUpdateSettings}
            onToggleAutostart={handleToggleAutostart}
            onToggleClaudeBridge={handleToggleClaudeBridge}
            onSendTestAlert={sendTestNotification}
            onClearHistory={handleClearHistory}
            onQuit={quitApp}
          />
        )}
      </main>
    </div>
  );
};
