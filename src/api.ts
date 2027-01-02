import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  BackupPreview,
  DashboardPayload,
  HistoryPoint,
  ManualService,
  ManualServiceInput,
  NotificationSoundStyle,
  PathValidationResult,
} from "./types";

const EVENT_STATE_UPDATED = "arsenal://state-updated";
const EVENT_VISIBILITY_CHANGED = "arsenal://visibility";

function isBrowserDemoMode(): boolean {
  if (typeof window === "undefined") return false;
  const hasTauri = Boolean(
    (window as unknown as { __TAURI_INTERNALS__?: unknown })
      .__TAURI_INTERNALS__,
  );
  if (hasTauri) return false;
  return new URLSearchParams(window.location.search).get("demo") === "1";
}

let demoState: DashboardPayload | null = null;
async function getDemoState(): Promise<DashboardPayload> {
  if (!demoState) {
    // Lazy-loaded so demo fixtures never ship in the main Tauri runtime chunk (EXT-019)
    const { createDemoPayload } = await import("./demoData");
    demoState = createDemoPayload();
  }
  return demoState;
}

export async function getDashboardState(): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) return structuredClone(await getDemoState());
  return invoke<DashboardPayload>("get_dashboard_state");
}

export async function refreshNow(): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    s.lastPollAt = new Date().toISOString();
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("refresh_now");
}

export async function refreshProvider(
  providerId: string,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    s.lastPollAt = new Date().toISOString();
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("refresh_provider", { providerId });
}

export async function validateCliPath(
  path: string,
): Promise<PathValidationResult> {
  if (isBrowserDemoMode()) {
    const trimmed = path.trim();
    return {
      exists: trimmed.length > 0,
      executable: trimmed.length > 0,
      resolvedPath: trimmed,
    };
  }
  return invoke<PathValidationResult>("validate_cli_path", { path });
}

export async function browseCliPath(): Promise<string | null> {
  if (isBrowserDemoMode()) return null;
  return invoke<string | null>("browse_cli_path");
}

export async function browseBackupJson(): Promise<string | null> {
  if (isBrowserDemoMode()) return null;
  return invoke<string | null>("browse_backup_json");
}

export async function snoozeAlerts(
  hours: number | null,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    s.settings.snoozeUntil =
      hours && hours > 0
        ? new Date(Date.now() + hours * 3_600_000).toISOString()
        : null;
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("snooze_alerts", { hours });
}

/**
 * Sends only the changed fields. The backend merges them onto its current
 * settings under its write lock, so changes made elsewhere (tray menu, snooze,
 * another in-flight edit) are never reverted by a stale UI snapshot.
 */
export async function patchSettings(
  patch: Partial<AppSettings>,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    s.settings = { ...s.settings, ...patch };
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("patch_settings", { patch });
}

export async function setAutostart(enabled: boolean): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    s.autostartEnabled = enabled;
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("set_autostart", { enabled });
}

export async function upsertManualService(
  input: ManualServiceInput,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    const now = new Date().toISOString();
    s.revision += 1;
    if (input.id) {
      const existing = s.manualServices.find((m) => m.id === input.id);
      const sameUnit = existing?.unit === input.unit;
      const sameMode = existing?.displayMode === input.displayMode;
      const prevVal = existing?.currentValue ?? input.currentValue;
      const delta =
        !sameUnit || !sameMode || input.resetSpentThisMonth
          ? 0
          : input.displayMode === "used"
            ? Math.max(0, input.currentValue - prevVal)
            : Math.max(0, prevVal - input.currentValue);
      s.manualServices = s.manualServices.map((m) =>
        m.id === input.id
          ? {
              ...m,
              ...input,
              id: m.id,
              spentThisMonth:
                input.resetSpentThisMonth || !sameUnit
                  ? 0
                  : Math.round(((m.spentThisMonth ?? 0) + delta) * 100) / 100,
              updatedAt: now,
            }
          : m,
      );
    } else {
      s.manualServices.push({
        ...input,
        id: `demo-${Date.now()}`,
        spentThisMonth: 0,
        spentMonthKey: now.slice(0, 7),
        updatedAt: now,
      });
    }
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("upsert_manual_service", { input });
}

export async function updateManualServiceValue(
  id: string,
  currentValue: number,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    s.manualServices = s.manualServices.map((m) =>
      m.id === id
        ? { ...m, currentValue, updatedAt: new Date().toISOString() }
        : m,
    );
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("update_manual_service_value", {
    id,
    currentValue,
  });
}

export async function renewManualService(
  id: string,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    s.manualServices = s.manualServices.map((m) => {
      if (m.id !== id) return m;
      const next = m.resetAt ? new Date(m.resetAt) : null;
      if (next && m.resetCadence === "daily") next.setDate(next.getDate() + 1);
      else if (next && m.resetCadence === "weekly") next.setDate(next.getDate() + 7);
      else next?.setMonth(next.getMonth() + 1);
      return {
        ...m,
        currentValue: m.displayMode === "used" ? 0 : m.maxValue,
        resetAt: next?.toISOString() ?? null,
        updatedAt: new Date().toISOString(),
      };
    });
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("renew_manual_service", { id });
}

export async function getBucketHistory(
  bucketId: string,
  hours: number,
): Promise<HistoryPoint[]> {
  if (isBrowserDemoMode()) {
    const { createDemoHistory } = await import("./demoData");
    return createDemoHistory(bucketId, hours);
  }
  return invoke<HistoryPoint[]>("get_bucket_history", { bucketId, hours });
}

export async function dismissNotices(): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    s.notices = [];
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("dismiss_notices");
}

export async function reorderManualServices(
  orderedIds: string[],
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    const map = new Map(s.manualServices.map((m) => [m.id, m]));
    s.manualServices = orderedIds
      .map((id) => map.get(id))
      .filter((x): x is NonNullable<typeof x> => Boolean(x));
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("reorder_manual_services", { orderedIds });
}

export async function deleteManualService(
  id: string,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    s.manualServices = s.manualServices.filter((m) => m.id !== id);
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("delete_manual_service", { id });
}

export async function restoreManualService(
  service: ManualService,
  index: number,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    if (!s.manualServices.some((m) => m.id === service.id)) {
      const next = [...s.manualServices];
      next.splice(Math.min(index, next.length), 0, service);
      s.manualServices = next;
    }
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("restore_manual_service", { service, index });
}

export async function setLiveApiKey(
  provider: "deepseek" | "openrouter",
  apiKey: string,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    if (provider === "deepseek") {
      s.hasDeepseekApiKey = apiKey.trim().length > 0;
    } else {
      s.hasOpenrouterApiKey = apiKey.trim().length > 0;
    }
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("set_live_api_key", { provider, apiKey });
}

export async function setManualApiKey(
  serviceId: string,
  apiKey: string,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    s.manualServices = s.manualServices.map((m) =>
      m.id === serviceId
        ? { ...m, hasApiKey: apiKey.trim().length > 0, lastSyncError: null }
        : m,
    );
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("set_manual_api_key", { serviceId, apiKey });
}

export async function syncManualServiceNow(
  serviceId: string,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("sync_manual_service_now", { serviceId });
}

export async function exportBackupJson(): Promise<string> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    return JSON.stringify(
      { version: 1, settings: s.settings, manualServices: s.manualServices },
      null,
      2,
    );
  }
  return invoke<string>("export_backup_json");
}

export async function exportBackupToDownloads(): Promise<string> {
  if (isBrowserDemoMode()) {
    return "C:\\Users\\demo\\Downloads\\ai-arsenal-backup-demo.json";
  }
  return invoke<string>("export_backup_to_downloads");
}

export async function previewBackupJson(
  jsonText: string,
): Promise<BackupPreview> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    const backup = JSON.parse(jsonText) as {
      exportedAt?: string;
      settings?: Partial<AppSettings>;
      manualServices?: ManualService[];
    };
    const next = backup.manualServices ?? [];
    return {
      exportedAt: backup.exportedAt ?? null,
      added: next
        .filter((n) => !s.manualServices.some((c) => c.id === n.id))
        .map((n) => n.name),
      removed: s.manualServices
        .filter((c) => !next.some((n) => n.id === c.id))
        .map((c) => c.name),
      changed: [],
      unchangedCount: next.filter((n) =>
        s.manualServices.some((c) => c.id === n.id),
      ).length,
      changedSettings: Object.entries(backup.settings ?? {})
        .filter(([key, value]) => {
          const current = s.settings[key as keyof AppSettings];
          return JSON.stringify(current) !== JSON.stringify(value);
        })
        .map(([key]) => key),
    };
  }
  return invoke<BackupPreview>("preview_backup_json", { jsonText });
}

export async function undoBackupImport(): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) return structuredClone(await getDemoState());
  return invoke<DashboardPayload>("undo_backup_import");
}

export async function importBackupJson(
  jsonText: string,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) return structuredClone(await getDemoState());
  return invoke<DashboardPayload>("import_backup_json", { jsonText });
}

export async function setClaudeBridge(
  enabled: boolean,
): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) {
    const s = await getDemoState();
    s.revision += 1;
    s.claudeBridgeInstalled = enabled;
    return structuredClone(s);
  }
  return invoke<DashboardPayload>("set_claude_bridge", { enabled });
}

export async function clearUsageHistory(): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) return structuredClone(await getDemoState());
  return invoke<DashboardPayload>("clear_usage_history");
}

export async function restoreUsageHistory(): Promise<DashboardPayload> {
  if (isBrowserDemoMode()) return structuredClone(await getDemoState());
  return invoke<DashboardPayload>("restore_usage_history");
}

export async function playTestSound(options?: {
  style?: NotificationSoundStyle;
  volume?: number;
  cue?: "test" | "reset" | "urgent" | "warn" | "critical";
}): Promise<void> {
  if (isBrowserDemoMode()) return;
  return invoke<void>("play_test_sound", {
    style: options?.style ?? null,
    volume: options?.volume ?? null,
    cue: options?.cue ?? null,
  });
}

export async function sendTestNotification(
  kind?: "default" | "reset",
): Promise<void> {
  if (isBrowserDemoMode()) return;
  return invoke<void>("send_test_notification", { kind: kind ?? null });
}

export async function isWindowVisible(): Promise<boolean> {
  if (isBrowserDemoMode()) return true;
  return invoke<boolean>("is_window_visible");
}

export async function setWindowTheme(
  resolvedTheme: string,
  acrylic = false,
): Promise<void> {
  if (isBrowserDemoMode()) return;
  return invoke<void>("set_window_theme", { resolvedTheme, acrylic });
}

export async function setMiniMode(
  enabled: boolean,
  heightPx?: number,
): Promise<void> {
  if (isBrowserDemoMode()) return;
  return invoke<void>("set_mini_mode", {
    enabled,
    heightPx: heightPx ?? null,
  });
}

export async function openExternalUrl(url: string): Promise<void> {
  if (isBrowserDemoMode()) {
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  return invoke<void>("open_external_url", { url });
}

export async function setBlurHideSuppressed(suppressed: boolean): Promise<void> {
  if (isBrowserDemoMode()) return;
  return invoke<void>("set_blur_hide_suppressed", { suppressed });
}

export async function hideWindow(): Promise<void> {
  if (isBrowserDemoMode()) return;
  return invoke<void>("hide_window");
}

export async function quitApp(): Promise<void> {
  if (isBrowserDemoMode()) return;
  return invoke<void>("quit_app");
}

export function onDashboardUpdated(
  cb: (payload: DashboardPayload) => void,
): Promise<UnlistenFn> {
  if (isBrowserDemoMode()) {
    return Promise.resolve(() => {});
  }
  return listen<DashboardPayload>(EVENT_STATE_UPDATED, (event) => {
    cb(event.payload);
  });
}

export function onVisibilityChanged(
  cb: (visible: boolean) => void,
): Promise<UnlistenFn> {
  if (isBrowserDemoMode()) {
    return Promise.resolve(() => {});
  }
  return listen<boolean>(EVENT_VISIBILITY_CHANGED, (event) => {
    cb(Boolean(event.payload));
  });
}
