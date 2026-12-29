import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  BatteryCharging,
  Bell,
  BellOff,
  BellRing,
  ClipboardCopy,
  Command,
  LayoutGrid,
  Maximize2,
  Minimize2,
  Moon,
  Palette,
  Pin,
  RefreshCw,
  Rows3,
  Search,
  Settings,
  SlidersHorizontal,
  Sparkles,
  Volume2,
  VolumeX,
  Wallet,
  X,
} from "lucide-react";
import type {
  AppSettings,
  ManualService,
  ProviderSnapshot,
  ThemeMode,
  WindowHeightPreset,
} from "../types";
import { formatUnitValue } from "../utils/format";
import { parseQuickLog } from "../utils/quickLog";
import type { HudDensity } from "./LiveProvidersTab";

export interface PaletteCommand {
  id: string;
  label: string;
  group: "Navigate" | "Actions" | "Theme" | "Providers" | "Vault";
  hint?: string;
  keywords?: string;
  previewTheme?: ThemeMode;
  icon: React.ReactNode;
  run: () => void;
}

interface CommandPaletteProps {
  open: boolean;
  isMac: boolean;
  providers: ProviderSnapshot[];
  manualServices: ManualService[];
  settings: AppSettings;
  hudDensity: HudDensity;
  miniMode: boolean;
  onClose: () => void;
  onSelectTab: (tab: "live" | "manual" | "settings") => void;
  onFocusProvider: (id: string) => void;
  onFocusManualService: (id: string) => void;
  onToggleDensity: () => void;
  onToggleMiniMode: () => void;
  onRefresh: () => void;
  onTogglePin: () => void;
  onCopyFleetStatus: () => void;
  onSetTheme: (theme: ThemeMode) => void;
  onPreviewTheme: (theme: ThemeMode | null) => void;
  onToggleNotifications: () => void;
  onToggleSound: () => void;
  onSnoozeAlerts: (hours: number | null) => void;
  onSetWindowHeight: (preset: WindowHeightPreset) => void;
  onToggleSmartPolling: () => void;
  /** Saves a value typed as e.g. `flow -100`. */
  onQuickLog: (service: ManualService, nextValue: number) => void;
}

const THEME_LABELS: { id: ThemeMode; label: string }[] = [
  { id: "obsidian", label: "Obsidian" },
  { id: "midnight", label: "Midnight" },
  { id: "glass", label: "Glass" },
  { id: "cyber", label: "Cyber" },
  { id: "light", label: "Light" },
  { id: "system", label: "System" },
];

export const CommandPalette: React.FC<CommandPaletteProps> = React.memo(
  ({
    open,
    isMac,
    providers,
    manualServices,
    settings,
    hudDensity,
    miniMode,
    onClose,
    onSelectTab,
    onFocusProvider,
    onFocusManualService,
    onToggleDensity,
    onToggleMiniMode,
    onRefresh,
    onTogglePin,
    onCopyFleetStatus,
    onSetTheme,
    onPreviewTheme,
    onToggleNotifications,
    onToggleSound,
    onSnoozeAlerts,
    onSetWindowHeight,
    onToggleSmartPolling,
    onQuickLog,
  }) => {
    const [query, setQuery] = useState("");
    const [activeIdx, setActiveIdx] = useState(0);
    const inputRef = useRef<HTMLInputElement>(null);
    const itemRefs = useRef<(HTMLButtonElement | null)[]>([]);

    useEffect(() => {
      if (open) {
        setQuery("");
        setActiveIdx(0);
        window.requestAnimationFrame(() => inputRef.current?.focus());
      } else {
        onPreviewTheme(null);
      }
    }, [open, onPreviewTheme]);

    const commands = useMemo<PaletteCommand[]>(() => {
      const mod = isMac ? "⌘" : "Ctrl+";
      const list: PaletteCommand[] = [
        {
          id: "refresh",
          label: "Refresh All Quotas Now",
          group: "Actions",
          hint: `${mod}R`,
          keywords: "poll sync reload update",
          icon: <RefreshCw size={13} />,
          run: onRefresh,
        },
        {
          id: "copy-status",
          label: "Copy Fleet Status Snapshot",
          group: "Actions",
          hint: `${mod}⇧C`,
          keywords: "clipboard share report summary export",
          icon: <ClipboardCopy size={13} />,
          run: onCopyFleetStatus,
        },
        {
          id: "toggle-mini",
          label: miniMode
            ? "Expand to Full HUD Mode"
            : "Switch to Compact Mini HUD Mode",
          group: "Actions",
          hint: `${mod}M`,
          keywords: "mini compact widget strip corner",
          icon: miniMode ? <Maximize2 size={13} /> : <Minimize2 size={13} />,
          run: onToggleMiniMode,
        },
        {
          id: "toggle-density",
          label:
            hudDensity === "bento"
              ? "Switch to Detailed HUD View"
              : "Switch to Compact Bento HUD",
          group: "Actions",
          keywords: "layout compact bento detailed view density",
          icon:
            hudDensity === "bento" ? (
              <Rows3 size={13} />
            ) : (
              <LayoutGrid size={13} />
            ),
          run: onToggleDensity,
        },
        {
          id: "toggle-pin",
          label: settings.pinWindow
            ? "Unpin Flyout Window"
            : "Pin Flyout Window Open",
          group: "Actions",
          hint: `${mod}P`,
          keywords: "always on top sticky keep open",
          icon: <Pin size={13} />,
          run: onTogglePin,
        },
        {
          id: "toggle-notifs",
          label: settings.notificationsEnabled
            ? "Pause Desktop Notifications"
            : "Enable Desktop Notifications",
          group: "Actions",
          keywords: "alerts toast mute silence",
          icon: settings.notificationsEnabled ? (
            <BellOff size={13} />
          ) : (
            <Bell size={13} />
          ),
          run: onToggleNotifications,
        },
        {
          id: "toggle-sound",
          label: settings.notificationSoundEnabled
            ? "Mute Alert Sounds"
            : "Unmute Alert Sounds",
          group: "Actions",
          keywords: "audio chime ping volume",
          icon: settings.notificationSoundEnabled ? (
            <VolumeX size={13} />
          ) : (
            <Volume2 size={13} />
          ),
          run: onToggleSound,
        },
        {
          id: "toggle-snooze",
          label:
            settings.snoozeUntil && Date.parse(settings.snoozeUntil) > Date.now()
              ? "Resume Snoozed Alerts"
              : "Snooze Alerts for 2 Hours",
          group: "Actions",
          keywords: "dnd quiet silence pause mute 2h snooze",
          icon:
            settings.snoozeUntil && Date.parse(settings.snoozeUntil) > Date.now() ? (
              <BellRing size={13} />
            ) : (
              <Moon size={13} />
            ),
          run: () =>
            onSnoozeAlerts(
              settings.snoozeUntil && Date.parse(settings.snoozeUntil) > Date.now()
                ? null
                : 2,
            ),
        },
        {
          id: "toggle-smart-polling",
          label: settings.smartPollingEnabled
            ? "Disable Smart Battery Polling"
            : "Enable Smart Battery Polling (2x Idle Backoff)",
          group: "Actions",
          keywords: "battery eco performance cpu poll idle",
          icon: <BatteryCharging size={13} />,
          run: onToggleSmartPolling,
        },
        ...(["compact", "standard", "tall"] as WindowHeightPreset[]).map(
          (preset) => ({
            id: `height-${preset}`,
            label: `Flyout Height: ${preset[0].toUpperCase()}${preset.slice(1)}`,
            group: "Actions" as const,
            hint:
              (settings.windowHeightPreset ?? "standard") === preset
                ? "Active"
                : undefined,
            keywords: `window size height preset ${preset}`,
            icon: <Maximize2 size={13} />,
            run: () => onSetWindowHeight(preset),
          }),
        ),
        {
          id: "tab-live",
          label: "Go to Live Quota",
          group: "Navigate",
          hint: `${mod}1`,
          keywords: "dashboard home agents",
          icon: <Activity size={13} />,
          run: () => onSelectTab("live"),
        },
        {
          id: "tab-manual",
          label: `Go to AI Credit Vault (${manualServices.length})`,
          group: "Navigate",
          hint: `${mod}2`,
          keywords: "manual services vault flow higgsfield credits balances",
          icon: <SlidersHorizontal size={13} />,
          run: () => onSelectTab("manual"),
        },
        {
          id: "tab-settings",
          label: "Go to Settings Studio",
          group: "Navigate",
          hint: isMac ? "⌘," : "Ctrl+3",
          keywords: "preferences config hotkey backup cli api key acrylic",
          icon: <Settings size={13} />,
          run: () => onSelectTab("settings"),
        },
        {
          id: "focus-all",
          label: "Show All Live Providers",
          group: "Providers",
          hint: "0",
          keywords: "reset filter clear all",
          icon: <Sparkles size={13} />,
          run: () => {
            onSelectTab("live");
            onFocusProvider("all");
          },
        },
      ];

      providers.forEach((p, idx) => {
        list.push({
          id: `focus-${p.id}`,
          label: `Focus ${p.name}`,
          group: "Providers",
          hint: idx < 3 ? String(idx + 1) : undefined,
          keywords: `${p.id} ${p.name} filter agent`,
          icon: <Sparkles size={13} style={{ color: p.accentColor }} />,
          run: () => {
            onSelectTab("live");
            onFocusProvider(p.id);
          },
        });
      });

      manualServices.forEach((svc) => {
        list.push({
          id: `vault-${svc.id}`,
          label: `Vault: ${svc.name}`,
          group: "Vault",
          hint: formatUnitValue(svc.currentValue, svc.unit, svc.currency),
          keywords: `${svc.name} ${svc.subtitle} ${svc.unit} credit balance`,
          icon: <Wallet size={13} style={{ color: svc.accentColor }} />,
          run: () => onFocusManualService(svc.id),
        });
      });

      THEME_LABELS.forEach((t) => {
        list.push({
          id: `theme-${t.id}`,
          label: `Theme: ${t.label}`,
          group: "Theme",
          hint: settings.theme === t.id ? "Active" : undefined,
          keywords: `appearance skin color dark light glass cyber ${t.id}`,
          previewTheme: t.id,
          icon: <Palette size={13} />,
          run: () => onSetTheme(t.id),
        });
      });

      return list;
    }, [
      hudDensity,
      isMac,
      manualServices,
      miniMode,
      onCopyFleetStatus,
      onFocusManualService,
      onFocusProvider,
      onRefresh,
      onSelectTab,
      onSetTheme,
      onSetWindowHeight,
      onSnoozeAlerts,
      onToggleDensity,
      onToggleMiniMode,
      onToggleNotifications,
      onTogglePin,
      onToggleSmartPolling,
      onToggleSound,
      providers,
      settings.notificationSoundEnabled,
      settings.notificationsEnabled,
      settings.pinWindow,
      settings.smartPollingEnabled,
      settings.snoozeUntil,
      settings.theme,
      settings.windowHeightPreset,
    ]);

    const filtered = useMemo(() => {
      const q = query.trim().toLowerCase();
      if (!q) return commands;
      const log = parseQuickLog(query, manualServices);
      if (log) {
        const { service, nextValue, capped } = log;
        const show = (value: number) =>
          formatUnitValue(value, service.unit, service.currency);
        const suffix = service.displayMode === "used" ? " used" : "";
        const command: PaletteCommand = {
          id: "quick-log",
          label: `${service.name}: ${show(service.currentValue)} → ${show(nextValue)}${suffix}`,
          group: "Vault",
          hint: capped ? (nextValue === 0 ? "Min" : "Max") : "Enter",
          icon: <Wallet size={13} style={{ color: service.accentColor }} />,
          run: () => onQuickLog(service, nextValue),
        };
        return [command];
      }
      return commands.filter((cmd) => {
        const hay = `${cmd.label} ${cmd.group} ${cmd.keywords ?? ""}`.toLowerCase();
        return q.split(/\s+/).every((part) => hay.includes(part));
      });
    }, [commands, manualServices, onQuickLog, query]);

    useEffect(() => {
      setActiveIdx(0);
    }, [query]);

    // Auto-scroll highlighted item into view & trigger live hover theme preview
    useEffect(() => {
      if (!open) return;
      const el = itemRefs.current[activeIdx];
      el?.scrollIntoView({ block: "nearest" });
      const activeCmd = filtered[activeIdx];
      onPreviewTheme(activeCmd?.previewTheme ?? null);
    }, [activeIdx, filtered, onPreviewTheme, open]);

    useEffect(() => {
      if (!open) return;
      const onKey = (e: KeyboardEvent) => {
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          onClose();
        } else if (e.key === "ArrowDown") {
          e.preventDefault();
          setActiveIdx((i) =>
            filtered.length > 0 ? (i + 1) % filtered.length : 0,
          );
        } else if (e.key === "ArrowUp") {
          e.preventDefault();
          setActiveIdx((i) =>
            filtered.length > 0
              ? (i - 1 + filtered.length) % filtered.length
              : 0,
          );
        } else if (e.key === "Enter") {
          e.preventDefault();
          const chosen = filtered[activeIdx];
          if (chosen) {
            onPreviewTheme(null);
            onClose();
            chosen.run();
          }
        }
      };
      window.addEventListener("keydown", onKey, true);
      return () => window.removeEventListener("keydown", onKey, true);
    }, [activeIdx, filtered, onClose, onPreviewTheme, open]);

    if (!open) return null;

    return (
      <div
        className="palette-backdrop"
        onClick={onClose}
        role="dialog"
        aria-modal="true"
        aria-label="Command palette"
      >
        <div
          className="palette-sheet"
          onClick={(e) => e.stopPropagation()}
          onMouseLeave={() => onPreviewTheme(null)}
        >
          <div className="palette-input-row">
            <Search size={13} className="palette-search-icon" />
            <input
              ref={inputRef}
              type="text"
              className="palette-input"
              placeholder="Search, or log spend: flow -100"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            <button
              type="button"
              className="icon-ghost-btn"
              onClick={onClose}
              aria-label="Close command palette"
            >
              <X size={13} />
            </button>
          </div>

          <div className="palette-list" role="listbox">
            {filtered.length === 0 ? (
              <div className="palette-empty">
                <Command size={14} />
                <span>No matching commands</span>
              </div>
            ) : (
              filtered.map((cmd, idx) => (
                <button
                  key={cmd.id}
                  ref={(el) => {
                    itemRefs.current[idx] = el;
                  }}
                  type="button"
                  role="option"
                  aria-selected={idx === activeIdx}
                  className={`palette-item ${idx === activeIdx ? "is-active" : ""}`}
                  onMouseEnter={() => setActiveIdx(idx)}
                  onClick={() => {
                    onPreviewTheme(null);
                    onClose();
                    cmd.run();
                  }}
                >
                  <span className="palette-item-icon">{cmd.icon}</span>
                  <span className="palette-item-label">{cmd.label}</span>
                  <span className="palette-item-group">{cmd.group}</span>
                  {cmd.hint && <kbd className="palette-kbd">{cmd.hint}</kbd>}
                </button>
              ))
            )}
          </div>
        </div>
      </div>
    );
  },
);
