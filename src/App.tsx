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
  browseBackupJson,
  browseCliPath,
  clearUsageHistory,
  deleteManualService,
  dismissNotices,
  exportBackupJson,
  exportBackupToDownloads,
  getDashboardState,
  hideWindow,
  importBackupJson,
  undoBackupImport,
  isWindowVisible,
  onDashboardUpdated,
  onVisibilityChanged,
  patchSettings,
  playTestSound,
  quitApp,
  refreshNow,
  refreshProvider,
  renewManualService,
  reorderManualServices,
  restoreManualService,
  restoreUsageHistory,
  sendTestNotification,
  setAutostart,
  setClaudeBridge,
  setLiveApiKey,
  setManualApiKey,
  setMiniMode,
  setWindowTheme,
  snoozeAlerts,
  syncManualServiceNow,
  updateManualServiceValue,
  upsertManualService,
  validateCliPath,
} from "./api";
import type {
  AppSettings,
  DashboardPayload,
  ManualService,
  ManualServiceInput,
  NotificationSoundStyle,
  ThemeMode,
  WindowHeightPreset,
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
import {
  SettingsTab,
  type SettingsSection,
} from "./components/SettingsTab";
import {
  DEFAULT_PROVIDER_CATALOG,
  DEFAULT_SETTINGS,
  buildFleetStatusReport,
  formatUnitValue,
  getHealthColor,
  getProviderMeta,
  isCycleMuted,
  isUsageLimit,
  usableReadings,
  setUse24hClock,
} from "./utils/format";
import { isMacOS } from "./utils/platform";

type ActiveTab = "live" | "manual" | "settings";

interface ToastState {
  kind: "error" | "success";
  message: string;
  undoLabel?: string;
  onUndo?: () => void;
  /** Overrides how long the toast stays. */
  durationMs?: number;
}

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
    supportsWindowsAcrylic: false,
    hasDeepseekApiKey: false,
    hasOpenrouterApiKey: false,
    providerCatalog: DEFAULT_PROVIDER_CATALOG,
    notificationPermission: null,
    lastPollAt: null,
  });
  const [refreshing, setRefreshing] = useState(false);
  const [refreshingProviderId, setRefreshingProviderId] = useState<
    string | null
  >(null);
  const [paletteOpen, setPaletteOpen] = useState(false);
  setUse24hClock(data.uses24hClock);
  const [miniMode, setMiniModeState] = useState(false);
  const [previewTheme, setPreviewTheme] = useState<ThemeMode | null>(null);
  const [focusedManualId, setFocusedManualId] = useState<string | null>(null);
  const [windowVisible, setWindowVisible] = useState(true);
  const [toast, setToast] = useState<ToastState | null>(null);
  const shellRef = useRef<HTMLDivElement>(null);
  const mainScrollRef = useRef<HTMLElement>(null);
  const lastHiddenAtRef = useRef<number | null>(null);
  const refreshingRef = useRef(false);
  refreshingRef.current = refreshing;
  const manualServicesRef = useRef<ManualService[]>(data.manualServices);
  manualServicesRef.current = data.manualServices;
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
    const ms =
      toast.durationMs ??
      (toast.onUndo ? 5500 : toast.kind === "error" ? 5000 : 3400);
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
        Boolean(data.supportsWindowsAcrylic) &&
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
  }, [
    data.settings.theme,
    data.settings.windowsAcrylic,
    data.supportsWindowsAcrylic,
    isMac,
    previewTheme,
  ]);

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
      if (document.hidden) {
        lastHiddenAtRef.current = Date.now();
      } else {
        triggerReveal();
        // Self-healing resync if returning after WebView2 TrySuspend (>10s hidden)
        if (
          lastHiddenAtRef.current !== null &&
          Date.now() - lastHiddenAtRef.current >= 10_000
        ) {
          getDashboardState()
            .then((payload) => {
              if (!disposed) applyPayload(payload);
            })
            .catch(() => {});
        }
        lastHiddenAtRef.current = null;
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
          if (!visible) lastHiddenAtRef.current = Date.now();
        }
      })
      .catch(() => {});

    onVisibilityChanged((visible) => {
      if (disposed) return;
      setWindowVisible(visible);
      setNativeWindowVisible(visible);
      if (!visible) {
        lastHiddenAtRef.current = Date.now();
      } else {
        triggerReveal();
        if (
          lastHiddenAtRef.current !== null &&
          Date.now() - lastHiddenAtRef.current >= 10_000
        ) {
          getDashboardState()
            .then((payload) => {
              if (!disposed) applyPayload(payload);
            })
            .catch(() => {});
        }
        lastHiddenAtRef.current = null;
      }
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

  /** Resolves `true` after a completed refresh; `false` if it failed or was already running. */
  const handleRefresh = useCallback(async (): Promise<boolean> => {
    if (refreshingRef.current) return false;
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
  // Settings writes send only the changed fields (EXT-002) and resolve `true` on
  // success. On failure the error toast is already shown, so callers must not
  // report success (EXT-001).
  const handlePatchSettings = useCallback(
    async (patch: Partial<AppSettings>): Promise<boolean> => {
      pendingSettingsCountRef.current += 1;
      setData((prev) => ({ ...prev, settings: { ...prev.settings, ...patch } }));
      try {
        const payload = await patchSettings(patch);
        pendingSettingsCountRef.current = Math.max(
          0,
          pendingSettingsCountRef.current - 1,
        );
        if (pendingSettingsCountRef.current === 0) {
          applyPayload(payload, true);
        }
        return true;
      } catch (err) {
        pendingSettingsCountRef.current = Math.max(
          0,
          pendingSettingsCountRef.current - 1,
        );
        reportError(err);
        // Re-fetch authoritative backend state on error so concurrent edits never corrupt rollback (EXT-054)
        getDashboardState()
          .then((fresh) => {
            if (pendingSettingsCountRef.current === 0) {
              setData((prev) => (fresh.revision >= prev.revision ? fresh : prev));
            }
          })
          .catch((e) => console.warn("[AI Arsenal] Failed to resync after settings error:", e));
        return false;
      }
    },
    [applyPayload, reportError],
  );

  const handleTogglePin = useCallback(
    () => handlePatchSettings({ pinWindow: !data.settings.pinWindow }),
    [data.settings.pinWindow, handlePatchSettings],
  );

  const computeMiniHeight = useCallback(
    (providerCount: number) => (providerCount > 3 ? 256 : 196),
    [],
  );

  const handleToggleMiniMode = useCallback(() => {
    const next = !miniMode;
    setMiniModeState(next);
    if (next) switchTab("live");
    setMiniMode(next, computeMiniHeight(data.providers.length)).catch((err) =>
      console.warn("[AI Arsenal] setMiniMode failed:", err),
    );
  }, [computeMiniHeight, data.providers.length, miniMode, switchTab]);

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

  const handleFocusManualService = useCallback(
    (id: string) => {
      if (miniMode) {
        setMiniModeState(false);
        setMiniMode(false).catch(() => {});
      }
      switchTab("manual");
      setFocusedManualId(id);
    },
    [miniMode, switchTab],
  );

  const handleSetTheme = useCallback(
    async (theme: ThemeMode) => {
      if (await handlePatchSettings({ theme })) {
        reportSuccess(`Theme switched to ${theme}`);
      }
    },
    [handlePatchSettings, reportSuccess],
  );

  const handleSetWindowHeight = useCallback(
    async (preset: WindowHeightPreset) => {
      if (await handlePatchSettings({ windowHeightPreset: preset })) {
        reportSuccess(`Flyout height set to ${preset}`);
      }
    },
    [handlePatchSettings, reportSuccess],
  );

  const handleToggleSmartPolling = useCallback(async () => {
    const next = !data.settings.smartPollingEnabled;
    if (!(await handlePatchSettings({ smartPollingEnabled: next }))) return;
    reportSuccess(
      next
        ? "Smart Battery Polling enabled (2× idle backoff)"
        : "Smart Battery Polling disabled",
    );
  }, [data.settings.smartPollingEnabled, handlePatchSettings, reportSuccess]);

  const handleSetLiveApiKey = useCallback(
    async (provider: "deepseek" | "openrouter", apiKey: string) => {
      const ok = await runPayloadAction(() => setLiveApiKey(provider, apiKey));
      if (ok) {
        const label = provider === "deepseek" ? "DeepSeek" : "OpenRouter";
        reportSuccess(
          apiKey.trim()
            ? `${label} key stored in secure OS vault`
            : `${label} API key cleared`,
        );
      }
      return ok;
    },
    [reportSuccess, runPayloadAction],
  );

  const handleToggleNotifications = useCallback(async () => {
    const next = !data.settings.notificationsEnabled;
    if (await handlePatchSettings({ notificationsEnabled: next })) {
      reportSuccess(next ? "Notifications enabled" : "Notifications paused");
    }
  }, [data.settings.notificationsEnabled, handlePatchSettings, reportSuccess]);

  const handleToggleSound = useCallback(async () => {
    const next = !data.settings.notificationSoundEnabled;
    if (await handlePatchSettings({ notificationSoundEnabled: next })) {
      reportSuccess(next ? "Alert sounds unmuted" : "Alert sounds muted");
    }
  }, [data.settings.notificationSoundEnabled, handlePatchSettings, reportSuccess]);

  const handleCopyFleetStatus = useCallback(async () => {
    const text = buildFleetStatusReport(data.providers, data.manualServices);
    try {
      await navigator.clipboard.writeText(text);
      reportSuccess("Fleet status copied to clipboard");
    } catch {
      reportError("Could not access clipboard");
    }
  }, [data.manualServices, data.providers, reportError, reportSuccess]);

  const handleHideProvider = useCallback(
    async (providerId: string) => {
      const current = data.settings.hiddenProviders ?? [];
      if (current.includes(providerId)) return;
      const meta = getProviderMeta(data.providerCatalog, providerId);
      if (meta.kind === "cli") {
        const cliIds = (data.providerCatalog ?? DEFAULT_PROVIDER_CATALOG)
          .filter((p) => p.kind === "cli")
          .map((p) => p.id);
        const hiddenCliCount = cliIds.filter((id) =>
          current.includes(id),
        ).length;
        if (cliIds.length - hiddenCliCount <= 1) {
          reportError("Keep at least one live provider enabled.");
          return;
        }
      }
      const ok = await handlePatchSettings({
        hiddenProviders: [...current, providerId],
      });
      if (ok) {
        reportSuccess("Provider hidden (re-enable in Settings → CLIs & Data)");
      }
    },
    [
      data.providerCatalog,
      data.settings.hiddenProviders,
      handlePatchSettings,
      reportError,
      reportSuccess,
    ],
  );

  // Keyboard-first navigation: Ctrl/Cmd+K command palette, Esc hides flyout,
  // Cmd/Ctrl+1/2/3/, switches tabs, Cmd/Ctrl+R refreshes, Cmd/Ctrl+P pins,
  // Cmd/Ctrl+M toggles Mini HUD, Cmd/Ctrl+Shift+C copies fleet report, and 1-5/0 focuses providers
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
    switchTab,
    tab,
  ]);

  const handleToggleAutostart = useCallback(
    async (enabled: boolean) => {
      setData((prev) => ({ ...prev, autostartEnabled: enabled }));
      const ok = await runPayloadAction(() => setAutostart(enabled));
      if (!ok) {
        setData((prev) => ({ ...prev, autostartEnabled: !enabled }));
      }
      return ok;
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
      return ok;
    },
    [runPayloadAction],
  );

  const handleSnoozeAlerts = useCallback(
    (hours: number | null) => runPayloadAction(() => snoozeAlerts(hours)),
    [runPayloadAction],
  );

  const handleUpsertManual = useCallback(
    (input: ManualServiceInput) =>
      runPayloadAction(() => upsertManualService(input)),
    [runPayloadAction],
  );

  const handleUpdateManualVal = useCallback(
    async (id: string, value: number) => {
      await runPayloadAction(() => updateManualServiceValue(id, value));
    },
    [runPayloadAction],
  );

  const handleRenewManual = useCallback(
    async (id: string) => {
      await runPayloadAction(() => renewManualService(id));
    },
    [runPayloadAction],
  );

  const handleQuickLog = useCallback(
    async (service: ManualService, nextValue: number) => {
      try {
        applyPayload(await updateManualServiceValue(service.id, nextValue));
        reportSuccess(
          `${service.name} is now ${formatUnitValue(nextValue, service.unit, service.currency)}${
            service.displayMode === "used" ? " used" : ""
          }`,
        );
      } catch (err) {
        reportError(err);
      }
    },
    [applyPayload, reportError, reportSuccess],
  );

  const handleToggleMuteProvider = useCallback(
    async (id: string) => {
      const { settings } = data;
      const muted = settings.mutedProviders.includes(id);
      await handlePatchSettings({
        mutedProviders: muted
          ? settings.mutedProviders.filter((p) => p !== id)
          : [...settings.mutedProviders, id],
      });
    },
    [data, handlePatchSettings],
  );

  const handleToggleMuteCycle = useCallback(
    async (bucketId: string, resetIso: string) => {
      const { settings } = data;
      const next = { ...settings.mutedResetCycles };
      if (isCycleMuted(next, bucketId, resetIso)) delete next[bucketId];
      else next[bucketId] = Math.floor(Date.parse(resetIso) / 1000);
      await handlePatchSettings({ mutedResetCycles: next });
    },
    [data, handlePatchSettings],
  );

  const handleReorderManual = useCallback(
    async (orderedIds: string[]) => {
      // Optimistic reorder for zero-latency drag & drop (snapshot read outside updater, EXT-054)
      const snapshot = manualServicesRef.current;
      setData((prev) => {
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
      const prevServices = manualServicesRef.current;
      setData((prev) => ({
        ...prev,
        manualServices: prev.manualServices.filter((m) => m.id !== svc.id),
      }));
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
            : "API key removed from secure vault",
        );
      }
      return ok;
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
        setToast({
          kind: "success",
          message: "Backup restored",
          durationMs: 10_000,
          onUndo: async () => {
            setToast(null);
            try {
              applyPayload(await undoBackupImport());
              reportSuccess("Import undone");
            } catch (err) {
              reportError(err);
            }
          },
        });
        return true;
      } catch (err) {
        reportError(err);
        return false;
      }
    },
    [applyPayload, reportError, reportSuccess],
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

  // Combined fleet readiness spectrum bar + Gen-Z vibe badge
  // Excludes synthetic `prepaid` API ref-scale buckets so low USD doesn't falsely flag LOW FUEL
  const fleetSpectrum = useMemo(() => {
    const activeFracs = data.providers
      .filter((p) => p.status === "ok")
      .flatMap(usableReadings)
      .filter(isUsageLimit)
      .map((b) => Math.max(0, Math.min(1, b.remainingFraction)));
    const hasExpiring =
      data.settings.notificationsEnabled &&
      data.settings.resetRemindersEnabled &&
      data.expiringQuotas.some((e) => !e.muted);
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
    const warnFrac = Math.max(0.01, Math.min(0.95, data.settings.warnThresholdPct / 100));
    if (min <= warnFrac) {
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
      color: getHealthColor(
        min,
        data.settings.warnThresholdPct,
        data.settings.criticalThresholdPct,
      ),
      vibe: "COOKING",
      tone: "is-cyan",
    };
  }, [
    data.expiringQuotas,
    data.providers,
    data.settings.criticalThresholdPct,
    data.settings.notificationsEnabled,
    data.settings.resetRemindersEnabled,
    data.settings.warnThresholdPct,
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
            onClick={() =>
              hideWindow().catch((err) =>
                console.warn("[AI Arsenal] hideWindow failed:", err),
              )
            }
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
            aria-current={tab === "settings" ? "page" : undefined}
            className={`nav-tab ${tab === "settings" ? "is-active" : ""}`}
            onClick={() => switchTab("settings")}
            title={isMac ? "Settings (⌘,)" : "Settings (Ctrl+3)"}
          >
            <Settings size={13} />
            <span>Settings</span>
          </button>
        </nav>
      )}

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

      {data.notices && data.notices.length > 0 && !miniMode && (
        <div className="notice-banner" role="alert">
          <AlertCircle size={13} className="toast-icon" />
          <div className="toast-message">
            {data.notices.map((notice) => (
              <p key={notice}>{notice}</p>
            ))}
          </div>
          <button
            type="button"
            className="icon-ghost-btn"
            onClick={() => runPayloadAction(dismissNotices)}
            aria-label="Dismiss data notice"
          >
            <X size={12} />
          </button>
        </div>
      )}

      <main ref={mainScrollRef} className="main-scroll">
        {(miniMode || tab === "live") && (
          <LiveProvidersTab
            providers={data.providers}
            providerCatalog={data.providerCatalog}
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
            miniMode={miniMode}
            filterId={providerFilterId}
            onFilterChange={setProviderFilterId}
            onRefreshProvider={handleRefreshProvider}
            onHideProvider={handleHideProvider}
            mutedProviders={data.settings.mutedProviders}
            mutedResetCycles={data.settings.mutedResetCycles}
            onToggleMuteProvider={handleToggleMuteProvider}
            onToggleMuteCycle={handleToggleMuteCycle}
            onToggleClaudeBridge={handleToggleClaudeBridge}
            onJumpToManual={() => {
              if (miniMode) {
                setMiniModeState(false);
                setMiniMode(false).catch(() => {});
              }
              switchTab("manual");
            }}
            onJumpToCliSettings={handleJumpToCliSettings}
            onCopyText={handleCopyText}
          />
        )}

        {!miniMode && tab === "manual" && (
          <ManualServicesTab
            services={data.manualServices}
            focusedServiceId={focusedManualId}
            onClearFocusedService={() => setFocusedManualId(null)}
            onUpsert={handleUpsertManual}
            onUpdateValue={handleUpdateManualVal}
            onRenew={handleRenewManual}
            mutedResetCycles={data.settings.mutedResetCycles}
            onToggleMuteCycle={handleToggleMuteCycle}
            onReorder={handleReorderManual}
            onDelete={handleDeleteManual}
            onSetApiKey={handleSetManualApiKey}
            onSyncService={handleSyncManualService}
          />
        )}

        {!miniMode && tab === "settings" && (
          <SettingsTab
            settings={data.settings}
            providers={data.providers}
            providerCatalog={data.providerCatalog}
            notificationPermission={data.notificationPermission}
            autostartEnabled={data.autostartEnabled}
            claudeBridgeInstalled={data.claudeBridgeInstalled}
            supportsWindowsAcrylic={Boolean(data.supportsWindowsAcrylic)}
            hasDeepseekApiKey={Boolean(data.hasDeepseekApiKey)}
            hasOpenrouterApiKey={Boolean(data.hasOpenrouterApiKey)}
            cliDiagnostics={data.cliDiagnostics}
            rescanning={refreshing}
            initialSection={settingsSection}
            onSectionChange={handleSettingsSectionChange}
            onPatchSettings={handlePatchSettings}
            onSetLiveApiKey={handleSetLiveApiKey}
            onPreviewTheme={setPreviewTheme}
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
          switchTab(nextTab);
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
        onSnoozeAlerts={handleSnoozeAlerts}
        onSetWindowHeight={handleSetWindowHeight}
        onToggleSmartPolling={handleToggleSmartPolling}
        onQuickLog={handleQuickLog}
      />
    </div>
  );
};
