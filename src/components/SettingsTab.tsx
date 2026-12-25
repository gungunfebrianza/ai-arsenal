import React, { useEffect, useRef, useState } from "react";
import {
  Bell,
  Copy,
  Download,
  Keyboard,
  Link2,
  Palette,
  Power,
  ShieldAlert,
  Sliders,
  Trash2,
  Upload,
} from "lucide-react";
import type { AppSettings, ThemeMode } from "../types";
import { ArsenalSlidebar } from "./ArsenalSlidebar";

interface SettingsTabProps {
  settings: AppSettings;
  autostartEnabled: boolean;
  claudeBridgeInstalled: boolean;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
  onToggleAutostart: (enabled: boolean) => Promise<void>;
  onToggleClaudeBridge: (enabled: boolean) => Promise<void>;
  onSendTestAlert: () => Promise<void>;
  onSaveBackupFile: () => Promise<string | null>;
  onCopyBackupJson: () => Promise<string | null>;
  onImportBackup: (jsonText: string) => Promise<boolean>;
  onNotify: (msg: string) => void;
  onClearHistory: () => Promise<void>;
  onQuit: () => Promise<void>;
}

const SHORTCUTS: { label: string; value: string | null }[] = [
  { label: "Ctrl+Shift+A", value: "Ctrl+Shift+A" },
  { label: "Alt+Shift+A", value: "Alt+Shift+A" },
  { label: "Ctrl+Alt+A", value: "Ctrl+Alt+A" },
  { label: "Off", value: null },
];

const THEMES: { id: ThemeMode; label: string }[] = [
  { id: "obsidian", label: "Obsidian" },
  { id: "midnight", label: "Midnight" },
  { id: "light", label: "Light" },
  { id: "system", label: "System" },
];

export const SettingsTab: React.FC<SettingsTabProps> = ({
  settings,
  autostartEnabled,
  claudeBridgeInstalled,
  onUpdateSettings,
  onToggleAutostart,
  onToggleClaudeBridge,
  onSendTestAlert,
  onSaveBackupFile,
  onCopyBackupJson,
  onImportBackup,
  onNotify,
  onClearHistory,
  onQuit,
}) => {
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [agyPathDraft, setAgyPathDraft] = useState(
    settings.agyPathOverride ?? "",
  );
  const [codexPathDraft, setCodexPathDraft] = useState(
    settings.codexPathOverride ?? "",
  );
  const [warnDraft, setWarnDraft] = useState(settings.warnThresholdPct);
  const [critDraft, setCritDraft] = useState(settings.criticalThresholdPct);

  useEffect(() => {
    setWarnDraft(settings.warnThresholdPct);
    setCritDraft(settings.criticalThresholdPct);
  }, [settings.warnThresholdPct, settings.criticalThresholdPct]);

  useEffect(() => {
    setAgyPathDraft(settings.agyPathOverride ?? "");
    setCodexPathDraft(settings.codexPathOverride ?? "");
  }, [settings.agyPathOverride, settings.codexPathOverride]);

  const flash = (msg: string) => onNotify(msg);

  const patch = async (partial: Partial<AppSettings>) => {
    await onUpdateSettings({ ...settings, ...partial });
  };

  return (
    <div className="tab-stack">

      <section className="settings-card">
        <div className="settings-card-head">
          <Palette size={13} />
          <h3>Appearance</h3>
        </div>

        <div className="setting-row is-stacked">
          <div className="setting-label-row">
            <strong>Theme</strong>
          </div>
          <div className="segmented-pills is-four">
            {THEMES.map((t) => (
              <button
                key={t.id}
                type="button"
                className={`seg-pill ${settings.theme === t.id ? "is-active" : ""}`}
                onClick={() => patch({ theme: t.id })}
              >
                {t.label}
              </button>
            ))}
          </div>
        </div>
      </section>

      <section className="settings-card">
        <div className="settings-card-head">
          <Sliders size={13} />
          <h3>Tray & Behavior</h3>
        </div>

        <div className="setting-row">
          <div>
            <strong>Start with Windows</strong>
            <span>Launch minimized in system tray on sign-in</span>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={autostartEnabled}
            className={`toggle-switch ${autostartEnabled ? "is-on" : ""}`}
            onClick={async () => {
              await onToggleAutostart(!autostartEnabled);
              flash(!autostartEnabled ? "Auto-start enabled" : "Auto-start off");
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

        <div className="setting-row is-stacked">
          <div className="setting-label-row">
            <strong>Tray Icon Badge Metric</strong>
          </div>
          <select
            className="settings-select"
            value={settings.trayMetric}
            onChange={(e) => patch({ trayMetric: e.target.value })}
          >
            <option value="lowest_all">
              Lowest Across All Live Providers (Auto)
            </option>
            <option value="lowest_antigravity">
              Antigravity — Lowest Bucket
            </option>
            <option value="gemini-5h">Antigravity — Gemini 5-Hour</option>
            <option value="gemini-weekly">Antigravity — Gemini Weekly</option>
            <option value="3p-5h">Antigravity — Partner 5-Hour</option>
            <option value="lowest_codex">OpenAI Codex — Lowest Bucket</option>
            <option value="codex-5h">OpenAI Codex — 5-Hour Limit</option>
            <option value="codex-weekly">OpenAI Codex — Weekly Limit</option>
            <option value="lowest_claude">Claude Code — Lowest Bucket</option>
            <option value="claude-5h">Claude Code — 5-Hour Limit</option>
            <option value="claude-weekly">Claude Code — Weekly Limit</option>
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
              <Keyboard size={11} style={{ verticalAlign: "-1px", marginRight: 5 }} />
              Global Toggle Hotkey
            </strong>
          </div>
          <div className="segmented-pills is-four">
            {SHORTCUTS.map((opt) => (
              <button
                key={opt.label}
                type="button"
                className={`seg-pill ${(settings.globalShortcut ?? null) === opt.value ? "is-active" : ""}`}
                onClick={async () => {
                  await patch({ globalShortcut: opt.value });
                  flash(
                    opt.value
                      ? `Hotkey set to ${opt.value}`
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

      <section className="settings-card">
        <div className="settings-card-head">
          <Link2 size={13} />
          <h3>Claude Code Bridge</h3>
        </div>

        <div className="setting-row">
          <div>
            <strong>Statusline Telemetry Plugin</strong>
            <span>
              Captures live 5h & 7d Claude rate limits via
              ~/.claude/statusline-plugins
            </span>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={claudeBridgeInstalled}
            className={`toggle-switch ${claudeBridgeInstalled ? "is-on" : ""}`}
            onClick={async () => {
              await onToggleClaudeBridge(!claudeBridgeInstalled);
              flash(
                !claudeBridgeInstalled
                  ? "Claude statusline bridge installed"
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
          <Bell size={13} />
          <h3>Low-Quota Desktop Alerts</h3>
        </div>

        <div className="setting-row">
          <div>
            <strong>Enable Windows Notifications</strong>
            <span>Notify when any live quota drops below thresholds</span>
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

        <div className="setting-row is-stacked">
          <div className="setting-label-row">
            <strong>Warning Alert Threshold</strong>
            <span className="mono-accent is-amber">
              {warnDraft}% remaining
            </span>
          </div>
          <ArsenalSlidebar
            value={warnDraft}
            max={90}
            unit="percent"
            accentColor="#f59e0b"
            compact
            hideSteppers
            onChange={(v) => {
              const nextWarn = Math.max(5, Math.round(v));
              setWarnDraft(nextWarn);
              if (critDraft > nextWarn) setCritDraft(nextWarn);
            }}
            onCommit={(v) => {
              const nextWarn = Math.max(5, Math.round(v));
              patch({
                warnThresholdPct: nextWarn,
                criticalThresholdPct: Math.min(critDraft, nextWarn),
              });
            }}
          />
        </div>

        <div className="setting-row is-stacked">
          <div className="setting-label-row">
            <strong>Critical Alert Threshold</strong>
            <span className="mono-accent is-red">{critDraft}% remaining</span>
          </div>
          <ArsenalSlidebar
            value={critDraft}
            max={Math.max(5, warnDraft)}
            unit="percent"
            accentColor="#ef4444"
            compact
            hideSteppers
            onChange={(v) => setCritDraft(Math.max(1, Math.round(v)))}
            onCommit={(v) =>
              patch({ criticalThresholdPct: Math.max(1, Math.round(v)) })
            }
          />
        </div>

        <button
          type="button"
          className="secondary-btn"
          onClick={async () => {
            await onSendTestAlert();
            flash("Test notification sent");
          }}
        >
          <ShieldAlert size={13} />
          <span>Send Test Notification</span>
        </button>
      </section>

      <section className="settings-card">
        <div className="settings-card-head">
          <Power size={13} />
          <h3>CLI Paths & Data</h3>
        </div>

        <div className="setting-row is-stacked">
          <div className="setting-label-row">
            <strong>Custom `agy.exe` Path (Optional)</strong>
          </div>
          <div className="path-input-row">
            <input
              type="text"
              className="settings-input"
              placeholder="Auto-detected from PATH / LocalAppData"
              value={agyPathDraft}
              onChange={(e) => setAgyPathDraft(e.target.value)}
            />
            <button
              type="button"
              className="mini-save-btn"
              onClick={async () => {
                await patch({
                  agyPathOverride: agyPathDraft.trim() || null,
                });
                flash("Antigravity path saved");
              }}
            >
              Save
            </button>
          </div>
        </div>

        <div className="setting-row is-stacked">
          <div className="setting-label-row">
            <strong>Custom `codex.exe` Path (Optional)</strong>
          </div>
          <div className="path-input-row">
            <input
              type="text"
              className="settings-input"
              placeholder="Auto-detected from PATH / LocalAppData"
              value={codexPathDraft}
              onChange={(e) => setCodexPathDraft(e.target.value)}
            />
            <button
              type="button"
              className="mini-save-btn"
              onClick={async () => {
                await patch({
                  codexPathOverride: codexPathDraft.trim() || null,
                });
                flash("Codex path saved");
              }}
            >
              Save
            </button>
          </div>
        </div>

        <div className="backup-actions-grid">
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
                flash("Could not access clipboard");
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
            onClick={() => fileInputRef.current?.click()}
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
              if (!file) return;
              const text = await file.text();
              const ok = await onImportBackup(text);
              if (ok) flash("Backup restored");
            }}
          />
        </div>

        <div className="danger-actions">
          <button
            type="button"
            className="secondary-btn"
            onClick={async () => {
              await onClearHistory();
              flash("Usage history cleared");
            }}
          >
            <Trash2 size={13} />
            <span>Clear History</span>
          </button>

          <button type="button" className="danger-btn" onClick={onQuit}>
            <Power size={13} />
            <span>Quit App</span>
          </button>
        </div>
      </section>
    </div>
  );
};
