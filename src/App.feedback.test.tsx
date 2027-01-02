// @vitest-environment jsdom
//
// Phase 1 regression tests (EXTERNALITIES.md EXT-001, EXT-002, EXT-030).
// Renders the real <App/> against an in-memory fake of the Tauri backend, so the
// whole path App → tab component → api.ts → invoke is exercised.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSettings, DashboardPayload, ManualService } from "./types";

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { App } from "./App";
import { createDemoPayload } from "./demoData";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

/** Minimal stand-in for the Rust backend: owns state, applies writes in call order. */
interface FakeBackend {
  state: DashboardPayload;
  /** Commands that reject with the given message. */
  failures: Record<string, string>;
  /** When set, settings writes wait on this promise before applying. */
  gate: Promise<void> | null;
  calls: string[];
}

let backend: FakeBackend;

function snapshot(): DashboardPayload {
  return structuredClone(backend.state);
}

function bump(mutate?: (s: DashboardPayload) => void): DashboardPayload {
  mutate?.(backend.state);
  backend.state.revision += 1;
  return snapshot();
}

async function fakeInvoke(cmd: string, args?: Record<string, unknown>) {
  backend.calls.push(cmd);
  if (backend.failures[cmd]) throw backend.failures[cmd];
  switch (cmd) {
    case "get_dashboard_state":
      return snapshot();
    case "is_window_visible":
      return true;
    case "update_settings": {
      const full = args?.settings as AppSettings;
      if (backend.gate) await backend.gate;
      return bump((s) => {
        s.settings = { ...full };
      });
    }
    case "patch_settings": {
      const patch = args?.patch as Partial<AppSettings>;
      if (backend.gate) await backend.gate;
      return bump((s) => {
        s.settings = { ...s.settings, ...patch };
      });
    }
    case "snooze_alerts":
      return bump((s) => {
        s.settings.snoozeUntil = args?.hours
          ? new Date(Date.now() + Number(args.hours) * 3_600_000).toISOString()
          : null;
      });
    case "set_autostart":
      return bump((s) => {
        s.autostartEnabled = Boolean(args?.enabled);
      });
    case "set_claude_bridge":
      return bump((s) => {
        s.claudeBridgeInstalled = Boolean(args?.enabled);
      });
    case "upsert_manual_service": {
      const input = args?.input as ManualService;
      return bump((s) => {
        s.manualServices = s.manualServices.map((m) =>
          m.id === input.id ? { ...m, ...input } : m,
        );
      });
    }
    case "set_manual_api_key":
      return bump((s) => {
        s.manualServices = s.manualServices.map((m) =>
          m.id === args?.serviceId ? { ...m, hasApiKey: true } : m,
        );
      });
    case "refresh_now":
    case "refresh_provider":
    case "clear_usage_history":
      return bump();
    case "get_bucket_history":
      return [];
    case "play_test_sound":
    case "send_test_notification":
    case "set_window_theme":
    case "set_mini_mode":
    case "set_blur_hide_suppressed":
    case "hide_window":
      return undefined;
    default:
      return snapshot();
  }
}

let container: HTMLDivElement;
let root: Root;

async function flush() {
  await act(async () => {
    for (let i = 0; i < 8; i += 1) await Promise.resolve();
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

const norm = (s: string | null | undefined) => (s ?? "").replace(/\s+/g, " ").trim();

function buttonByText(
  text: string | RegExp,
  scope: ParentNode = container,
): HTMLButtonElement {
  const match = Array.from(scope.querySelectorAll("button")).find((b) =>
    typeof text === "string" ? norm(b.textContent) === text : text.test(norm(b.textContent)),
  );
  if (!match) throw new Error(`No button with text "${text}"`);
  return match;
}

function buttonByLabel(label: string): HTMLButtonElement {
  const match = container.querySelector<HTMLButtonElement>(
    `button[aria-label="${label}"]`,
  );
  if (!match) throw new Error(`No button labelled "${label}"`);
  return match;
}

function switchInRow(rowText: string): HTMLButtonElement {
  const row = Array.from(container.querySelectorAll(".setting-row")).find((r) =>
    norm(r.textContent).includes(rowText),
  );
  const sw = row?.querySelector<HTMLButtonElement>('button[role="switch"]');
  if (!sw) throw new Error(`No switch in row "${rowText}"`);
  return sw;
}

function typeInto(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    Object.getPrototypeOf(input),
    "value",
  )!.set!;
  setter.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

async function click(el: HTMLElement) {
  await act(async () => {
    el.click();
  });
  await flush();
}

type Section = "Alerts" | "CLIs";

async function openSettings(section?: Section) {
  await click(buttonByText("Settings"));
  if (section) {
    const sub = Array.from(
      container.querySelectorAll<HTMLButtonElement>(".settings-subtab"),
    ).find((b) => norm(b.textContent).includes(section));
    if (!sub) throw new Error(`No settings section "${section}"`);
    await click(sub);
  }
}

async function runPaletteCommand(label: string) {
  await act(async () => {
    window.dispatchEvent(
      new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true }),
    );
  });
  await flush();
  const item = Array.from(
    document.querySelectorAll<HTMLButtonElement>('button[role="option"]'),
  ).find((b) => norm(b.querySelector(".palette-item-label")?.textContent) === label);
  if (!item) throw new Error(`No palette command "${label}"`);
  await click(item);
}

const toastText = () =>
  norm(
    Array.from(container.querySelectorAll('[role="alert"], [role="status"]'))
      .map((el) => el.textContent)
      .join(" | "),
  );
const errorToast = () => container.querySelector('[role="alert"]');

beforeEach(() => {
  const state = createDemoPayload();
  state.revision = 1;
  state.settings = {
    ...state.settings,
    notificationsEnabled: true,
    notificationSoundEnabled: true,
    snoozeUntil: null,
    globalShortcut: "Ctrl+Shift+A",
    pinWindow: false,
    theme: "obsidian",
    agyPathOverride: null,
  };
  state.autostartEnabled = false;
  state.claudeBridgeInstalled = false;
  backend = { state, failures: {}, gate: null, calls: [] };
  invokeMock.mockReset();
  invokeMock.mockImplementation(fakeInvoke);
  window.matchMedia = vi.fn().mockReturnValue({
    matches: false,
    addEventListener: () => {},
    removeEventListener: () => {},
  }) as unknown as typeof window.matchMedia;
  Element.prototype.scrollTo = () => {};
  Element.prototype.scrollIntoView = () => {};
  window.scrollTo = () => {};
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

const SETTINGS_FAIL = "Failed to register global shortcut Alt+Shift+A";
const SETTINGS_WRITE_FAILS = {
  update_settings: SETTINGS_FAIL,
  patch_settings: SETTINGS_FAIL,
};

describe("EXT-001: failed actions never end in a success toast", () => {
  const cases: {
    name: string;
    section?: Section;
    failures: Record<string, string>;
    target: () => HTMLButtonElement;
  }[] = [
    {
      name: "Settings: global hotkey pill",
      failures: SETTINGS_WRITE_FAILS,
      target: () => buttonByText("Alt+Shift+A"),
    },
    {
      name: "Settings: start-at-login switch",
      failures: { set_autostart: "Autostart is unavailable" },
      target: () => switchInRow("sign-in"),
    },
    {
      name: "Settings: Snooze 2h",
      section: "Alerts",
      failures: { snooze_alerts: "Disk full" },
      target: () => buttonByText("Snooze 2h"),
    },
    {
      name: "Settings: Test Sound",
      section: "Alerts",
      failures: { play_test_sound: "Audio device unavailable" },
      target: () => buttonByText("Test Sound"),
    },
    {
      name: "Settings: Reset Alert",
      section: "Alerts",
      failures: { send_test_notification: "Notifications are blocked" },
      target: () => buttonByText("Reset Alert"),
    },
    {
      name: "Settings: Test Alert",
      section: "Alerts",
      failures: { send_test_notification: "Notifications are blocked" },
      target: () => buttonByText("Test Alert"),
    },
    {
      name: "Settings: CLI Re-scan",
      section: "CLIs",
      failures: { refresh_now: "Poll failed" },
      target: () => buttonByText("Re-scan"),
    },
    {
      name: "Settings: Claude bridge switch",
      section: "CLIs",
      failures: { set_claude_bridge: "Permission denied" },
      target: () => switchInRow("statusline"),
    },
  ];

  for (const tc of cases) {
    it(`${tc.name}: error toast stays, no success toast`, async () => {
      await renderApp();
      await openSettings(tc.section);
      backend.failures = tc.failures;

      await click(tc.target());

      const expected = Object.values(tc.failures)[0];
      // Only the error may be on screen: no success message replaced or joined it.
      expect(toastText()).toBe(norm(errorToast()?.textContent ?? "<no error toast>"));
      expect(toastText()).toContain(expected);
    });
  }

  const paletteCases = [
    "Pause Desktop Notifications",
    "Flyout Height: Tall",
  ];
  for (const label of paletteCases) {
    it(`Palette: "${label}" keeps the error toast`, async () => {
      await renderApp();
      backend.failures = SETTINGS_WRITE_FAILS;

      await runPaletteCommand(label);

      expect(toastText()).toBe(norm(errorToast()?.textContent ?? "<no error toast>"));
      expect(toastText()).toContain(SETTINGS_FAIL);
    });
  }

  it("successful hotkey change still shows the success toast", async () => {
    await renderApp();
    await openSettings();

    await click(buttonByText("Alt+Shift+A"));

    expect(errorToast()).toBeNull();
    expect(toastText()).toContain("Hotkey set to Alt+Shift+A");
    expect(backend.state.settings.globalShortcut).toBe("Alt+Shift+A");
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

    // The second click happens while the first write is still in flight.
    await click(buttonByText("Midnight"));
    await click(switchInRow("Pin Flyout Window"));

    release();
    backend.gate = null;
    await flush();

    expect(backend.state.settings.theme).toBe("midnight");
    expect(backend.state.settings.pinWindow).toBe(true);
  });

  it("a tray toggle made while the window holds an old snapshot survives a UI edit", async () => {
    await renderApp();
    await openSettings();

    // The tray menu flips notifications server-side; the window has not seen the event yet.
    backend.state.settings.notificationsEnabled = false;

    await click(buttonByText("Midnight"));

    expect(backend.state.settings.theme).toBe("midnight");
    expect(backend.state.settings.notificationsEnabled).toBe(false);
  });

  it("header pin toggle does not revert a concurrent snooze", async () => {
    await renderApp();

    const until = new Date(Date.now() + 3_600_000).toISOString();
    backend.state.settings.snoozeUntil = until;

    const pin = container.querySelector<HTMLButtonElement>(
      ".top-actions .chrome-btn[title*='Pin']",
    );
    if (!pin) throw new Error("No header pin button");
    await click(pin);

    expect(backend.state.settings.pinWindow).toBe(true);
    expect(backend.state.settings.snoozeUntil).toBe(until);
  });
});

describe("EXT-030: Vault editor keeps input when a save fails", () => {
  async function openEditor(): Promise<ManualService> {
    const svc = backend.state.manualServices[0];
    await click(buttonByText(/^My Arsenal/));
    await click(buttonByLabel(`Edit ${svc.name}`));
    return svc;
  }

  // The drawer is portalled into document.body.
  const drawer = () => document.querySelector(".drawer-sheet");
  const nameInput = () =>
    drawer()?.querySelector<HTMLInputElement>("input[type='text']") ?? null;

  it("failed save leaves the drawer open with the typed name", async () => {
    await renderApp();
    await openEditor();
    await act(async () => typeInto(nameInput()!, "Renamed service"));
    await flush();

    backend.failures = { upsert_manual_service: "Disk full" };
    await click(buttonByText("Save Changes", document));

    expect(errorToast()?.textContent).toContain("Disk full");
    expect(drawer()).not.toBeNull();
    expect(nameInput()?.value).toBe("Renamed service");
  });

  it("failed save does not store the API key or replace the error with its success", async () => {
    backend.state.manualServices[0] = {
      ...backend.state.manualServices[0],
      apiProvider: "deepseek",
      hasApiKey: false,
    };
    await renderApp();
    await openEditor();
    const keyInput = drawer()?.querySelector<HTMLInputElement>(
      "input[type='password']",
    );
    if (!keyInput) throw new Error("No API key input");
    await act(async () => typeInto(keyInput, "sk-test-key"));
    await flush();

    backend.failures = { upsert_manual_service: "Disk full" };
    await click(buttonByText("Save Changes", document));

    expect(toastText()).toBe(norm(errorToast()?.textContent ?? "<no error toast>"));
    expect(toastText()).toContain("Disk full");
    expect(backend.calls).not.toContain("set_manual_api_key");
    expect(drawer()).not.toBeNull();
  });

  it("successful save closes the drawer", async () => {
    await renderApp();
    const svc = await openEditor();

    await click(buttonByText("Save Changes", document));

    expect(errorToast()).toBeNull();
    expect(drawer()).toBeNull();
    expect(backend.calls).toContain("upsert_manual_service");
    expect(backend.state.manualServices[0].id).toBe(svc.id);
  });
});

describe("EXT-038: API-balance error cards expose valid actions", () => {
  it("hides Copy CLI cmd, shows API Key Settings, and hides DeepSeek via patch_settings", async () => {
    backend.state.providers.push({
      id: "deepseek-api",
      name: "DeepSeek API",
      kind: "api_balance",
      status: "error",
      badge: "HTTP 401",
      sourceLabel: "Official DeepSeek balance API",
      error: "HTTP 401: Unauthorized",
      description: null,
      accentColor: "#3b82f6",
      groups: [],
      metrics: [],
      dailyActivity: [],
      updatedAt: new Date().toISOString(),
    });
    await renderApp();

    const panels = Array.from(container.querySelectorAll(".provider-panel"));
    const dsPanel = panels.find((el) => el.textContent?.includes("DeepSeek API"));
    expect(dsPanel).toBeDefined();
    expect(dsPanel!.textContent).not.toContain("Copy CLI cmd");
    expect(dsPanel!.textContent).toContain("API Key Settings");

    const hideBtn = Array.from(dsPanel!.querySelectorAll("button")).find(
      (b) => norm(b.textContent ?? "") === "Hide",
    );
    expect(hideBtn).toBeDefined();
    await click(hideBtn!);
    expect(backend.state.settings.hiddenProviders).toContain("deepseek-api");
  });
});
