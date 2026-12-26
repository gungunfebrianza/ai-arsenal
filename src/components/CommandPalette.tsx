import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  Bell,
  BellOff,
  ClipboardCopy,
  Command,
  LayoutGrid,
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
  X,
} from "lucide-react";
import type {
  AppSettings,
  ManualService,
  ProviderSnapshot,
  ThemeMode,
} from "../types";
import type { HudDensity } from "./LiveProvidersTab";

export interface PaletteCommand {
  id: string;
  label: string;
  group: "Navigate" | "Actions" | "Theme" | "Providers";
  hint?: string;
  keywords?: string;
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
  onClose: () => void;
  onSelectTab: (tab: "live" | "manual" | "settings") => void;
  onFocusProvider: (id: string) => void;
  onToggleDensity: () => void;
  onRefresh: () => void;
  onTogglePin: () => void;
  onCopyFleetStatus: () => void;
  onSetTheme: (theme: ThemeMode) => void;
  onToggleNotifications: () => void;
  onToggleSound: () => void;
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
    onClose,
    onSelectTab,
    onFocusProvider,
    onToggleDensity,
    onRefresh,
    onTogglePin,
    onCopyFleetStatus,
    onSetTheme,
    onToggleNotifications,
    onToggleSound,
  }) => {
    const [query, setQuery] = useState("");
    const [activeIdx, setActiveIdx] = useState(0);
    const inputRef = useRef<HTMLInputElement>(null);

    useEffect(() => {
      if (open) {
        setQuery("");
        setActiveIdx(0);
        window.requestAnimationFrame(() => inputRef.current?.focus());
      }
    }, [open]);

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
          label: `Go to My Arsenal (${manualServices.length})`,
          group: "Navigate",
          hint: `${mod}2`,
          keywords: "manual services custom slider credits cursor openrouter",
          icon: <SlidersHorizontal size={13} />,
          run: () => onSelectTab("manual"),
        },
        {
          id: "tab-settings",
          label: "Go to Settings Studio",
          group: "Navigate",
          hint: isMac ? "⌘," : "Ctrl+3",
          keywords: "preferences config hotkey backup cli",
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
          hint: String(idx + 1),
          keywords: `${p.id} ${p.name} filter agent`,
          icon: <Sparkles size={13} style={{ color: p.accentColor }} />,
          run: () => {
            onSelectTab("live");
            onFocusProvider(p.id);
          },
        });
      });

      THEME_LABELS.forEach((t) => {
        list.push({
          id: `theme-${t.id}`,
          label: `Theme: ${t.label}`,
          group: "Theme",
          hint: settings.theme === t.id ? "Active" : undefined,
          keywords: `appearance color dark light glass ${t.id}`,
          icon: <Palette size={13} />,
          run: () => onSetTheme(t.id),
        });
      });

      return list;
    }, [
      hudDensity,
      isMac,
      manualServices.length,
      onCopyFleetStatus,
      onFocusProvider,
      onRefresh,
      onSelectTab,
      onSetTheme,
      onToggleDensity,
      onToggleNotifications,
      onTogglePin,
      onToggleSound,
      providers,
      settings.notificationSoundEnabled,
      settings.notificationsEnabled,
      settings.pinWindow,
      settings.theme,
    ]);

    const filtered = useMemo(() => {
      const q = query.trim().toLowerCase();
      if (!q) return commands;
      return commands.filter((cmd) => {
        const hay = `${cmd.label} ${cmd.group} ${cmd.keywords ?? ""}`.toLowerCase();
        return q.split(/\s+/).every((part) => hay.includes(part));
      });
    }, [commands, query]);

    useEffect(() => {
      setActiveIdx(0);
    }, [query]);

    useEffect(() => {
      if (!open) return;
      const onKey = (e: KeyboardEvent) => {
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          onClose();
        } else if (e.key === "ArrowDown") {
          e.preventDefault();
          setActiveIdx((i) => (filtered.length > 0 ? (i + 1) % filtered.length : 0));
        } else if (e.key === "ArrowUp") {
          e.preventDefault();
          setActiveIdx((i) =>
            filtered.length > 0 ? (i - 1 + filtered.length) % filtered.length : 0,
          );
        } else if (e.key === "Enter") {
          e.preventDefault();
          const chosen = filtered[activeIdx];
          if (chosen) {
            onClose();
            chosen.run();
          }
        }
      };
      window.addEventListener("keydown", onKey, true);
      return () => window.removeEventListener("keydown", onKey, true);
    }, [activeIdx, filtered, onClose, open]);

    if (!open) return null;

    return (
      <div
        className="palette-backdrop"
        onClick={onClose}
        role="dialog"
        aria-modal="true"
        aria-label="Command palette"
      >
        <div className="palette-sheet" onClick={(e) => e.stopPropagation()}>
          <div className="palette-input-row">
            <Search size={13} className="palette-search-icon" />
            <input
              ref={inputRef}
              type="text"
              className="palette-input"
              placeholder="Type a command, provider, or theme..."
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
                  type="button"
                  role="option"
                  aria-selected={idx === activeIdx}
                  className={`palette-item ${idx === activeIdx ? "is-active" : ""}`}
                  onMouseEnter={() => setActiveIdx(idx)}
                  onClick={() => {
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
