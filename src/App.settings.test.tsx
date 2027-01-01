// @vitest-environment jsdom
//
// Phase 1 regression tests (EXTERNALITIES.md EXT-001, EXT-002).
// Renders the real <App/> against an in-memory fake of the Tauri backend so the
// full path App → SettingsTab → api.ts → invoke is exercised.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSettings, DashboardPayload } from "./types";

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { App } from "./App";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

const BASE_SETTINGS: AppSettings = {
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

/** Minimal stand-in for the Rust backend: owns settings, serializes writes in call order. */
interface FakeBackend {
  settings: AppSettings;
  revision: number;
  autostart: boolean;
  bridge: boolean;
  /** Commands that reject with the given message. */
  failures: Record<string, string>;
  /** When set, settings writes wait on this promise before applying. */
  gate: Promise<void> | null;
}

let backend: FakeBackend;

function payload(): DashboardPayload {
  return {
    revision: backend.revision,
    providers: [],
    manualServices: [],
    burnRates: [],
    expiringQuotas: [],
    cliDiagnostics: [],
    settings: { ...backend.settings },
    autostartEnabled: backend.autostart,
    claudeBridgeInstalled: backend.bridge,
    lastPollAt: null,
  };
}

function bump(): DashboardPayload {
  backend.revision += 1;
  return payload();
}

async function fakeInvoke(cmd: string, args?: Record<string, unknown>) {
  if (backend.failures[cmd]) throw backend.failures[cmd];
  switch (cmd) {
    case "get_dashboard_state":
      return payload();
    case "is_window_visible":
      return true;
    case "refresh_now":
      return bump();
    case "update_settings": {
      const full = args?.settings as AppSettings;
      if (backend.gate) await backend.gate;
      backend.settings = { ...full };
      return bump();
    }
    case "patch_settings": {
      const patch = args?.patch as Partial<AppSettings>;
      if (backend.gate) await backend.gate;
      backend.settings = { ...backend.settings, ...patch };
      return bump();
    }
    case "set_autostart":
      backend.autostart = Boolean(args?.enabled);
      return bump();
    case "set_claude_bridge":
      backend.bridge = Boolean(args?.enabled);
      return bump();
    case "clear_usage_history":
    case "upsert_manual_service":
      return bump();
    case "play_test_sound":
    case "send_test_notification":
      return undefined;
    default:
      return undefined;
  }
}

let container: HTMLDivElement;
let root: Root;

async function flush() {
  await act(async () => {
    for (let i = 0; i < 5; i += 1) await Promise.resolve();
  });
}

async function renderApp() {
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  await act(async () => {
    root.render(<App />);
  });
  await flush();
}

function buttonByText(text: string): HTMLButtonElement {
  const match = Array.from(container.querySelectorAll("button")).find(
    (b) => b.textContent?.trim() === text,
  );
  if (!match) throw new Error(`No button with text "${text}"`);
  return match;
}

function switchInRow(rowText: string): HTMLButtonElement {
  const row = Array.from(container.querySelectorAll(".setting-row")).find((r) =>
    r.textContent?.includes(rowText),
  );
  const sw = row?.querySelector<HTMLButtonElement>('button[role="switch"]');
  if (!sw) throw new Error(`No switch in row "${rowText}"`);
  return sw;
}

async function click(el: HTMLElement) {
  await act(async () => {
    el.click();
  });
  await flush();
}

async function openSettings(section?: "Alerts & Sound" | "CLIs & Data") {
  await click(buttonByText("Settings"));
  if (section) {
    const sub = Array.from(
      container.querySelectorAll<HTMLButtonElement>(".settings-subtab"),
    ).find((b) => b.textContent?.includes(section));
    if (!sub) throw new Error(`No settings section "${section}"`);
    await click(sub);
  }
}

const errorToast = () => container.querySelector('[role="alert"]');
const successToast = () => container.querySelector('[role="status"]');

beforeEach(() => {
  backend = {
    settings: { ...BASE_SETTINGS },
    revision: 1,
    autostart: false,
    bridge: false,
    failures: {},
    gate: null,
  };
  invokeMock.mockReset();
  invokeMock.mockImplementation(fakeInvoke);
  window.matchMedia = vi.fn().mockReturnValue({
    matches: false,
    addEventListener: () => {},
    removeEventListener: () => {},
  }) as unknown as typeof window.matchMedia;
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

const SETTINGS_WRITE_FAILS = {
  update_settings: "Failed to register global shortcut Alt+Shift+A",
  patch_settings: "Failed to register global shortcut Alt+Shift+A",
};

describe("EXT-001: failed Settings actions never end in a success toast", () => {
  const cases: {
    name: string;
    section?: "Alerts & Sound" | "CLIs & Data";
    failures: Record<string, string>;
    target: () => HTMLButtonElement;
  }[] = [
    {
      name: "global hotkey pill",
      failures: SETTINGS_WRITE_FAILS,
      target: () => buttonByText("Alt+Shift+A"),
    },
    {
      name: "start-at-login switch",
      failures: { set_autostart: "Autostart is unavailable" },
      target: () => switchInRow("Start with Windows"),
    },
    {
      name: "Test Sound",
      section: "Alerts & Sound",
      failures: { play_test_sound: "Audio device unavailable" },
      target: () => buttonByText("Test Sound"),
    },
    {
      name: "Reset Alert",
      section: "Alerts & Sound",
      failures: { send_test_notification: "Notifications are blocked" },
      target: () => buttonByText("Reset Alert"),
    },
    {
      name: "Test Alert",
      section: "Alerts & Sound",
      failures: { send_test_notification: "Notifications are blocked" },
      target: () => buttonByText("Test Alert"),
    },
    {
      name: "CLI Re-scan",
      section: "CLIs & Data",
      failures: { refresh_now: "Poll failed" },
      target: () => buttonByText("Re-scan"),
    },
    {
      name: "Claude bridge switch",
      section: "CLIs & Data",
      failures: { set_claude_bridge: "Permission denied" },
      target: () => switchInRow("statusline-plugins"),
    },
    {
      name: "agy path Save",
      section: "CLIs & Data",
      failures: SETTINGS_WRITE_FAILS,
      target: () => buttonByText("Save"),
    },
    {
      name: "Clear History",
      section: "CLIs & Data",
      failures: { clear_usage_history: "Disk full" },
      target: () => buttonByText("Clear History"),
    },
  ];

  for (const tc of cases) {
    it(`${tc.name}: error toast stays, no success toast`, async () => {
      await renderApp();
      await openSettings(tc.section);
      backend.failures = tc.failures;

      await click(tc.target());

      const expected = Object.values(tc.failures)[0];
      expect(errorToast()?.textContent).toContain(expected);
      expect(successToast()).toBeNull();
    });
  }

  it("successful hotkey change still shows the success toast", async () => {
    await renderApp();
    await openSettings();

    await click(buttonByText("Alt+Shift+A"));

    expect(errorToast()).toBeNull();
    expect(successToast()?.textContent).toContain("Hotkey set to Alt+Shift+A");
    expect(backend.settings.globalShortcut).toBe("Alt+Shift+A");
  });
});

describe("EXT-002: settings writes never revert other fields", () => {
  it("two interleaved UI edits both persist", async () => {
    await renderApp();
    await openSettings();

    let release!: () => void;
    backend.gate = new Promise<void>((r) => {
      release = r;
    });

    // Second click happens while the first write is still in flight.
    await click(buttonByText("Midnight"));
    await click(switchInRow("Pin Flyout Window"));

    release();
    backend.gate = null;
    await flush();

    expect(backend.settings.theme).toBe("midnight");
    expect(backend.settings.pinWindow).toBe(true);
  });

  it("a tray toggle made while the window holds an old snapshot survives a UI edit", async () => {
    await renderApp();
    await openSettings();

    // Tray menu flips notifications server-side; the window has not received the event yet.
    backend.settings = { ...backend.settings, notificationsEnabled: false };

    await click(buttonByText("Midnight"));

    expect(backend.settings.theme).toBe("midnight");
    expect(backend.settings.notificationsEnabled).toBe(false);
  });

  it("header pin toggle does not revert concurrent server-side changes", async () => {
    await renderApp();

    backend.settings = { ...backend.settings, notificationSoundEnabled: false };

    const pin = container.querySelector<HTMLButtonElement>(
      ".top-actions .chrome-btn[title*='Pin flyout']",
    );
    if (!pin) throw new Error("No header pin button");
    await click(pin);

    expect(backend.settings.pinWindow).toBe(true);
    expect(backend.settings.notificationSoundEnabled).toBe(false);
  });
});

describe("EXT-030: manual-service editor keeps input when a save fails", () => {
  async function openEditorWithPreset() {
    await click(buttonByText("My Arsenal"));
    await click(buttonByText("Add Service"));
    const preset = container.querySelector<HTMLButtonElement>(
      ".drawer-preset-chip",
    );
    if (!preset) throw new Error("No preset chip");
    await click(preset);
  }

  const drawer = () => container.querySelector(".drawer-sheet");
  const nameInput = () =>
    container.querySelector<HTMLInputElement>(".drawer-sheet input[type='text']");

  it("failed save leaves the drawer open with the typed name", async () => {
    await renderApp();
    await openEditorWithPreset();
    const typedName = nameInput()?.value;
    expect(typedName).toBeTruthy();

    backend.failures = { upsert_manual_service: "Disk full" };
    await click(buttonByText("Add to Arsenal"));

    expect(errorToast()?.textContent).toContain("Disk full");
    expect(drawer()).not.toBeNull();
    expect(nameInput()?.value).toBe(typedName);
  });

  it("successful save closes the drawer", async () => {
    await renderApp();
    await openEditorWithPreset();

    await click(buttonByText("Add to Arsenal"));

    expect(errorToast()).toBeNull();
    expect(drawer()).toBeNull();
  });
});
