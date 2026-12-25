import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  DashboardPayload,
  ManualServiceInput,
} from "./types";

export const EVENT_STATE_UPDATED = "arsenal://state-updated";

export async function getDashboardState(): Promise<DashboardPayload> {
  return invoke<DashboardPayload>("get_dashboard_state");
}

export async function refreshNow(): Promise<DashboardPayload> {
  return invoke<DashboardPayload>("refresh_now");
}

export async function updateSettings(
  settings: AppSettings,
): Promise<DashboardPayload> {
  return invoke<DashboardPayload>("update_settings", { settings });
}

export async function setAutostart(enabled: boolean): Promise<DashboardPayload> {
  return invoke<DashboardPayload>("set_autostart", { enabled });
}

export async function upsertManualService(
  input: ManualServiceInput,
): Promise<DashboardPayload> {
  return invoke<DashboardPayload>("upsert_manual_service", { input });
}

export async function updateManualServiceValue(
  id: string,
  currentValue: number,
): Promise<DashboardPayload> {
  return invoke<DashboardPayload>("update_manual_service_value", {
    id,
    currentValue,
  });
}

export async function reorderManualServices(
  orderedIds: string[],
): Promise<DashboardPayload> {
  return invoke<DashboardPayload>("reorder_manual_services", { orderedIds });
}

export async function deleteManualService(
  id: string,
): Promise<DashboardPayload> {
  return invoke<DashboardPayload>("delete_manual_service", { id });
}

export async function exportBackupJson(): Promise<string> {
  return invoke<string>("export_backup_json");
}

export async function exportBackupToDownloads(): Promise<string> {
  return invoke<string>("export_backup_to_downloads");
}

export async function importBackupJson(
  jsonText: string,
): Promise<DashboardPayload> {
  return invoke<DashboardPayload>("import_backup_json", { jsonText });
}

export async function setClaudeBridge(
  enabled: boolean,
): Promise<DashboardPayload> {
  return invoke<DashboardPayload>("set_claude_bridge", { enabled });
}

export async function clearUsageHistory(): Promise<DashboardPayload> {
  return invoke<DashboardPayload>("clear_usage_history");
}

export async function sendTestNotification(): Promise<void> {
  return invoke<void>("send_test_notification");
}

export async function hideWindow(): Promise<void> {
  return invoke<void>("hide_window");
}

export async function quitApp(): Promise<void> {
  return invoke<void>("quit_app");
}

export function onDashboardUpdated(
  cb: (payload: DashboardPayload) => void,
): Promise<UnlistenFn> {
  return listen<DashboardPayload>(EVENT_STATE_UPDATED, (event) => {
    cb(event.payload);
  });
}
