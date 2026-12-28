import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  Bell,
  Bot,
  CalendarClock,
  Cpu,
  Edit3,
  Flame,
  Globe,
  GripVertical,
  KeyRound,
  Layers,
  LayoutGrid,
  List,
  Plus,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Terminal,
  Trash2,
  Wallet,
  X,
  Zap,
} from "lucide-react";
import type {
  ManualApiProvider,
  ManualDisplayMode,
  ManualService,
  ManualServiceInput,
  ManualUnit,
  ResetCadence,
} from "../types";
import { ArsenalSlidebar } from "./ArsenalSlidebar";
import { CountdownText, RelativeTimeText } from "./ClockText";

interface ManualServicesTabProps {
  services: ManualService[];
  onUpsert: (input: ManualServiceInput) => Promise<void>;
  onUpdateValue: (id: string, value: number) => Promise<void>;
  onReorder: (orderedIds: string[]) => Promise<void>;
  onDelete: (service: ManualService, index: number) => Promise<void>;
  onSetApiKey: (serviceId: string, apiKey: string) => Promise<void>;
  onSyncService: (serviceId: string) => Promise<void>;
}

interface ServicePreset {
  label: string;
  name: string;
  subtitle: string;
  iconKey: string;
  accentColor: string;
  unit: ManualUnit;
  displayMode: ManualDisplayMode;
  maxValue: number;
  currentValue: number;
  resetLabel: string;
  resetCadence?: ResetCadence | null;
  apiProvider?: ManualApiProvider | null;
}

const PRESETS: ServicePreset[] = [
  {
    label: "Cursor Pro",
    name: "Cursor",
    subtitle: "Fast Premium Requests",
    iconKey: "terminal",
    accentColor: "#06b6d4",
    unit: "requests",
    displayMode: "remaining",
    maxValue: 500,
    currentValue: 420,
    resetLabel: "Monthly billing cycle",
    resetCadence: "monthly",
  },
  {
    label: "OpenRouter",
    name: "OpenRouter",
    subtitle: "Prepaid API Credits",
    iconKey: "zap",
    accentColor: "#8b5cf6",
    unit: "usd",
    displayMode: "remaining",
    maxValue: 50,
    currentValue: 38.5,
    resetLabel: "Prepaid balance",
    apiProvider: "openrouter",
  },
  {
    label: "Midjourney",
    name: "Midjourney",
    subtitle: "Fast GPU Minutes",
    iconKey: "flame",
    accentColor: "#ec4899",
    unit: "credits",
    displayMode: "remaining",
    maxValue: 900,
    currentValue: 740,
    resetLabel: "Monthly renewal",
    resetCadence: "monthly",
  },
  {
    label: "DeepSeek API",
    name: "DeepSeek",
    subtitle: "API Credit Pool",
    iconKey: "cpu",
    accentColor: "#3b82f6",
    unit: "usd",
    displayMode: "remaining",
    maxValue: 20,
    currentValue: 17.25,
    resetLabel: "No expiry",
    apiProvider: "deepseek",
  },
  {
    label: "Perplexity Pro",
    name: "Perplexity",
    subtitle: "Pro Search Quota",
    iconKey: "globe",
    accentColor: "#10b981",
    unit: "percent",
    displayMode: "remaining",
    maxValue: 100,
    currentValue: 90,
    resetLabel: "Daily rolling",
    resetCadence: "daily",
  },
  {
    label: "Custom AI Pool",
    name: "Custom AI",
    subtitle: "Credits / Budget",
    iconKey: "sparkles",
    accentColor: "#f59e0b",
    unit: "credits",
    displayMode: "remaining",
    maxValue: 1000,
    currentValue: 1000,
    resetLabel: "Monthly",
    resetCadence: "monthly",
  },
];

const ACCENT_SWATCHES = [
  "#10b981",
  "#06b6d4",
  "#3b82f6",
  "#8b5cf6",
  "#ec4899",
  "#f59e0b",
  "#ef4444",
];

const ICON_OPTIONS = [
  { key: "sparkles", Icon: Sparkles },
  { key: "bot", Icon: Bot },
  { key: "terminal", Icon: Terminal },
  { key: "zap", Icon: Zap },
  { key: "cpu", Icon: Cpu },
  { key: "flame", Icon: Flame },
  { key: "globe", Icon: Globe },
  { key: "layers", Icon: Layers },
];

function renderServiceIcon(key: string, size = 14) {
  const found = ICON_OPTIONS.find((item) => item.key === key);
  const Comp = found ? found.Icon : Sparkles;
  return <Comp size={size} />;
}

function isoToLocalDatetimeInput(iso: string | null | undefined): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function localDatetimeInputToIso(val: string): string | null {
  if (!val.trim()) return null;
  const d = new Date(val);
  if (Number.isNaN(d.getTime())) return null;
  return d.toISOString();
}

const DEFAULT_FORM: ManualServiceInput = {
  id: null,
  name: "",
  subtitle: "",
  iconKey: "sparkles",
  accentColor: "#06b6d4",
  unit: "percent",
  displayMode: "remaining",
  currentValue: 100,
  maxValue: 100,
  resetLabel: "Monthly",
  resetCadence: null,
  nextResetAt: null,
  autoResetEnabled: false,
  apiProvider: null,
  notes: "",
  alertBelowPct: 20,
};

interface ManualServiceCardProps {
  svc: ManualService;
  index: number;
  canReorder: boolean;
  activeValue: number;
  compactView: boolean;
  pulseKey: number;
  syncing: boolean;
  isDragging: boolean;
  isDropTarget: boolean;
  isArmedDrag: boolean;
  onArmDrag: (id: string | null) => void;
  onDragStartCard: (e: React.DragEvent, id: string) => void;
  onDragOverCard: (e: React.DragEvent, id: string) => void;
  onDragLeaveCard: (e: React.DragEvent, id: string) => void;
  onDropCard: (e: React.DragEvent, id: string) => void;
  onDragEndCard: () => void;
  onMove: (index: number, dir: -1 | 1) => void;
  onReset: (svc: ManualService) => void;
  onEdit: (svc: ManualService) => void;
  onDelete: (svc: ManualService, index: number) => void;
  onSync: (id: string) => void;
  onSlideChange: (id: string, val: number) => void;
  onSlideCommit: (id: string, val: number) => void;
}

const ManualServiceCard: React.FC<ManualServiceCardProps> = React.memo(
  ({
    svc,
    index,
    canReorder,
    activeValue,
    compactView,
    pulseKey,
    syncing,
    isDragging,
    isDropTarget,
    isArmedDrag,
    onArmDrag,
    onDragStartCard,
    onDragOverCard,
    onDragLeaveCard,
    onDropCard,
    onDragEndCard,
    onMove,
    onReset,
    onEdit,
    onDelete,
    onSync,
    onSlideChange,
    onSlideCommit,
  }) => {
    return (
      <article
        className={`manual-card ${compactView ? "is-compact-card" : ""} ${isDragging ? "is-card-dragging" : ""} ${isDropTarget ? "is-drop-target" : ""}`}
        style={{ "--card-accent": svc.accentColor } as React.CSSProperties}
        draggable={canReorder && isArmedDrag}
        onDragStart={(e) => onDragStartCard(e, svc.id)}
        onDragOver={(e) => onDragOverCard(e, svc.id)}
        onDragLeave={(e) => onDragLeaveCard(e, svc.id)}
        onDrop={(e) => onDropCard(e, svc.id)}
        onDragEnd={onDragEndCard}
      >
        <div className="manual-card-head">
          <div className="manual-card-identity">
            {canReorder && (
              <button
                type="button"
                className="drag-grip-btn"
                title="Drag card to reorder (or press ↑ / ↓)"
                aria-label={`Reorder ${svc.name}`}
                onMouseEnter={() => onArmDrag(svc.id)}
                onMouseLeave={() => {
                  if (!isDragging) onArmDrag(null);
                }}
                onPointerDown={() => onArmDrag(svc.id)}
                onKeyDown={(e) => {
                  if (e.key === "ArrowUp") {
                    e.preventDefault();
                    onMove(index, -1);
                  } else if (e.key === "ArrowDown") {
                    e.preventDefault();
                    onMove(index, 1);
                  }
                }}
              >
                <GripVertical size={12} />
              </button>
            )}
            <div className="manual-icon-badge">
              {renderServiceIcon(svc.iconKey, 14)}
            </div>
            <div className="manual-titles">
              <div className="manual-name-row">
                <h3>{svc.name}</h3>
                {svc.apiProvider && svc.hasApiKey && (
                  <span
                    className="manual-live-tag"
                    title={`Live balance sync enabled (${svc.apiProvider})`}
                  >
                    API
                  </span>
                )}
                {svc.alertBelowPct !== null && (
                  <span
                    className="manual-alert-tag"
                    title={`Notifies when remaining balance drops to ${svc.alertBelowPct}% or lower`}
                  >
                    <Bell size={9} />
                    {svc.alertBelowPct}%
                  </span>
                )}
              </div>
              {!compactView && (
                <p className="manual-subtitle">
                  {svc.subtitle || "Manual tracker"}
                  {svc.nextResetAt ? (
                    <>
                      {" · ↺ "}
                      <CountdownText isoTime={svc.nextResetAt} compact />
                    </>
                  ) : svc.resetLabel ? (
                    <> · {svc.resetLabel}</>
                  ) : null}
                  {" · "}
                  <RelativeTimeText isoTime={svc.updatedAt} />
                </p>
              )}
            </div>
          </div>

          <div className="manual-action-inline">
            {svc.apiProvider && svc.hasApiKey && (
              <button
                type="button"
                className="icon-ghost-btn"
                onClick={() => onSync(svc.id)}
                disabled={syncing}
                title={`Sync live balance from ${svc.apiProvider}`}
                aria-label={`Sync ${svc.name} balance`}
              >
                <RefreshCw size={12} className={syncing ? "spin" : ""} />
              </button>
            )}
            <button
              type="button"
              className="icon-ghost-btn"
              onClick={() => onReset(svc)}
              title={
                svc.displayMode === "remaining"
                  ? "Refill to 100%"
                  : "Reset usage to 0"
              }
              aria-label={`Reset ${svc.name}`}
            >
              <RotateCcw size={12} />
            </button>
            <button
              type="button"
              className="icon-ghost-btn"
              onClick={() => onEdit(svc)}
              title="Edit service"
              aria-label={`Edit ${svc.name}`}
            >
              <Edit3 size={12} />
            </button>
            <button
              type="button"
              className="icon-ghost-btn is-danger"
              onClick={() => onDelete(svc, index)}
              title="Delete service (Undo available)"
              aria-label={`Delete ${svc.name}`}
            >
              <Trash2 size={12} />
            </button>
          </div>
        </div>

        <ArsenalSlidebar
          itemId={svc.id}
          value={activeValue}
          max={svc.maxValue}
          unit={svc.unit}
          displayMode={svc.displayMode}
          accentColor={svc.accentColor}
          alertThresholdPct={svc.alertBelowPct}
          compact={compactView}
          pulseKey={pulseKey}
          onChangeById={onSlideChange}
          onCommitById={onSlideCommit}
        />

        {svc.lastSyncError && (
          <p className="manual-sync-error" role="alert">
            <AlertTriangle size={11} />
            <span>{svc.lastSyncError}</span>
          </p>
        )}

        {!compactView && svc.notes && (
          <p className="manual-note">{svc.notes}</p>
        )}
      </article>
    );
  },
);

export const ManualServicesTab: React.FC<ManualServicesTabProps> = ({
  services,
  onUpsert,
  onUpdateValue,
  onReorder,
  onDelete,
  onSetApiKey,
  onSyncService,
}) => {
  const [draftValues, setDraftValues] = useState<Record<string, number>>({});
  const [pulseKeys, setPulseKeys] = useState<Record<string, number>>({});
  const [compactView, setCompactView] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [form, setForm] = useState<ManualServiceInput>(DEFAULT_FORM);
  const initialFormSnapshotRef = useRef<string>("");
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const [apiKeyDraft, setApiKeyDraft] = useState("");
  const [savingApiKey, setSavingApiKey] = useState(false);
  const [syncingId, setSyncingId] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [dragOverId, setDragOverId] = useState<string | null>(null);
  const [armedDragId, setArmedDragId] = useState<string | null>(null);

  const isFormDirty = useMemo(() => {
    if (!drawerOpen) return false;
    return (
      JSON.stringify(form) !== initialFormSnapshotRef.current ||
      apiKeyDraft.trim().length > 0
    );
  }, [drawerOpen, form, apiKeyDraft]);

  const requestCloseDrawer = useCallback(() => {
    if (isFormDirty && !confirmDiscard) {
      setConfirmDiscard(true);
      return;
    }
    setConfirmDiscard(false);
    setDrawerOpen(false);
  }, [isFormDirty, confirmDiscard]);

  useEffect(() => {
    if (!armedDragId) return;
    const disarm = () => setArmedDragId(null);
    window.addEventListener("pointerup", disarm);
    window.addEventListener("pointercancel", disarm);
    return () => {
      window.removeEventListener("pointerup", disarm);
      window.removeEventListener("pointercancel", disarm);
    };
  }, [armedDragId]);

  // Smart Escape inside Drawer: blur focused input/select first before closing drawer
  useEffect(() => {
    if (!drawerOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      const activeEl = document.activeElement as HTMLElement | null;
      const tag = activeEl?.tagName;
      if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") {
        activeEl?.blur();
        return;
      }
      requestCloseDrawer();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [drawerOpen, requestCloseDrawer]);

  const openCreate = useCallback((preset?: ServicePreset) => {
    const nextForm: ManualServiceInput = preset
      ? {
          id: null,
          name: preset.name,
          subtitle: preset.subtitle,
          iconKey: preset.iconKey,
          accentColor: preset.accentColor,
          unit: preset.unit,
          displayMode: preset.displayMode,
          currentValue: preset.currentValue,
          maxValue: preset.maxValue,
          resetLabel: preset.resetLabel,
          resetCadence: preset.resetCadence ?? null,
          nextResetAt: null,
          autoResetEnabled: false,
          apiProvider: preset.apiProvider ?? null,
          notes: "",
          alertBelowPct: 20,
        }
      : { ...DEFAULT_FORM };
    initialFormSnapshotRef.current = JSON.stringify(nextForm);
    setForm(nextForm);
    setApiKeyDraft("");
    setConfirmDiscard(false);
    setDrawerOpen(true);
  }, []);

  const openEdit = useCallback((svc: ManualService) => {
    const nextForm: ManualServiceInput = {
      id: svc.id,
      name: svc.name,
      subtitle: svc.subtitle,
      iconKey: svc.iconKey,
      accentColor: svc.accentColor,
      unit: svc.unit,
      displayMode: svc.displayMode,
      currentValue: svc.currentValue,
      maxValue: svc.maxValue,
      resetLabel: svc.resetLabel,
      resetCadence: svc.resetCadence ?? null,
      nextResetAt: svc.nextResetAt ?? null,
      autoResetEnabled: Boolean(svc.autoResetEnabled),
      apiProvider: svc.apiProvider ?? null,
      notes: svc.notes,
      alertBelowPct: svc.alertBelowPct,
    };
    initialFormSnapshotRef.current = JSON.stringify(nextForm);
    setForm(nextForm);
    setApiKeyDraft("");
    setConfirmDiscard(false);
    setDrawerOpen(true);
  }, []);

  const editingService = useMemo(
    () => (form.id ? services.find((s) => s.id === form.id) ?? null : null),
    [form.id, services],
  );

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!form.name.trim()) return;
    setSaving(true);
    try {
      await onUpsert({
        ...form,
        maxValue: Math.max(1, form.maxValue),
        currentValue: Math.max(
          0,
          Math.min(Math.max(1, form.maxValue), form.currentValue),
        ),
        resetLabel: form.resetLabel?.trim() ? form.resetLabel.trim() : null,
      });
      if (form.id && form.apiProvider && apiKeyDraft.trim()) {
        await onSetApiKey(form.id, apiKeyDraft.trim());
      }
      setConfirmDiscard(false);
      setDrawerOpen(false);
    } finally {
      setSaving(false);
    }
  };

  const handleSaveApiKeyOnly = async () => {
    if (!form.id) return;
    setSavingApiKey(true);
    try {
      // Persist newly selected apiProvider first so immediate post-store sync succeeds
      if (form.apiProvider !== (editingService?.apiProvider ?? null)) {
        await onUpsert({
          ...form,
          maxValue: Math.max(1, form.maxValue),
          currentValue: Math.max(
            0,
            Math.min(Math.max(1, form.maxValue), form.currentValue),
          ),
          resetLabel: form.resetLabel?.trim() ? form.resetLabel.trim() : null,
        });
      }
      await onSetApiKey(form.id, apiKeyDraft.trim());
      setApiKeyDraft("");
    } finally {
      setSavingApiKey(false);
    }
  };

  const handleClearApiKey = async () => {
    if (!form.id) return;
    setSavingApiKey(true);
    try {
      await onSetApiKey(form.id, "");
      setApiKeyDraft("");
    } finally {
      setSavingApiKey(false);
    }
  };

  const handleQuickPresetAdd = async (preset: ServicePreset) => {
    await onUpsert({
      id: null,
      name: preset.name,
      subtitle: preset.subtitle,
      iconKey: preset.iconKey,
      accentColor: preset.accentColor,
      unit: preset.unit,
      displayMode: preset.displayMode,
      currentValue: preset.currentValue,
      maxValue: preset.maxValue,
      resetLabel: preset.resetLabel,
      resetCadence: preset.resetCadence ?? null,
      nextResetAt: null,
      autoResetEnabled: false,
      apiProvider: preset.apiProvider ?? null,
      notes: "",
      alertBelowPct: 20,
    });
  };

  const handleSlideChange = useCallback((id: string, val: number) => {
    setDraftValues((prev) => ({ ...prev, [id]: val }));
  }, []);

  const handleSlideCommit = useCallback(
    async (id: string, val: number) => {
      setDraftValues((prev) => ({ ...prev, [id]: val }));
      await onUpdateValue(id, val);
      setDraftValues((prev) => {
        if (prev[id] !== val) return prev;
        const next = { ...prev };
        delete next[id];
        return next;
      });
    },
    [onUpdateValue],
  );

  const handleResetService = useCallback(
    async (svc: ManualService) => {
      const target = svc.displayMode === "remaining" ? svc.maxValue : 0;
      setPulseKeys((prev) => ({ ...prev, [svc.id]: (prev[svc.id] ?? 0) + 1 }));
      await handleSlideCommit(svc.id, target);
    },
    [handleSlideCommit],
  );

  const handleSync = useCallback(
    async (id: string) => {
      setSyncingId(id);
      try {
        await onSyncService(id);
      } finally {
        setSyncingId((cur) => (cur === id ? null : cur));
      }
    },
    [onSyncService],
  );

  const handleMove = useCallback(
    async (index: number, dir: -1 | 1) => {
      const nextIdx = index + dir;
      if (nextIdx < 0 || nextIdx >= services.length) return;
      const ids = services.map((s) => s.id);
      const [moved] = ids.splice(index, 1);
      ids.splice(nextIdx, 0, moved);
      await onReorder(ids);
    },
    [services, onReorder],
  );

  const handleDropReorder = useCallback(
    async (sourceId: string, targetId: string) => {
      setDraggingId(null);
      setDragOverId(null);
      if (sourceId === targetId) return;
      const ids = services.map((s) => s.id);
      const fromIdx = ids.indexOf(sourceId);
      const toIdx = ids.indexOf(targetId);
      if (fromIdx < 0 || toIdx < 0) return;
      const [moved] = ids.splice(fromIdx, 1);
      ids.splice(toIdx, 0, moved);
      await onReorder(ids);
    },
    [services, onReorder],
  );

  const handleDragStartCard = useCallback(
    (e: React.DragEvent, id: string) => {
      if (armedDragId !== id) {
        e.preventDefault();
        return;
      }
      setDraggingId(id);
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", id);
    },
    [armedDragId],
  );

  const handleDragOverCard = useCallback(
    (e: React.DragEvent, id: string) => {
      if (!draggingId || draggingId === id) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      setDragOverId((prev) => (prev === id ? prev : id));
    },
    [draggingId],
  );

  // Fix drag-over flicker: ignore dragleave when pointer moves into a child element
  const handleDragLeaveCard = useCallback((e: React.DragEvent, id: string) => {
    const related = e.relatedTarget as Node | null;
    if (related && e.currentTarget.contains(related)) return;
    setDragOverId((prev) => (prev === id ? null : prev));
  }, []);

  const handleDropCard = useCallback(
    (e: React.DragEvent, id: string) => {
      e.preventDefault();
      const src = draggingId || e.dataTransfer.getData("text/plain");
      if (src) handleDropReorder(src, id);
      setArmedDragId(null);
    },
    [draggingId, handleDropReorder],
  );

  const handleDragEndCard = useCallback(() => {
    setDraggingId(null);
    setDragOverId(null);
    setArmedDragId(null);
  }, []);

  const poolSummary = useMemo(() => {
    if (services.length === 0) return null;
    let usdRemaining = 0;
    let usdCount = 0;
    let lowCount = 0;
    for (const s of services) {
      const val =
        draftValues[s.id] !== undefined ? draftValues[s.id] : s.currentValue;
      const ratio = Math.max(0, Math.min(1, val / Math.max(1, s.maxValue)));
      const remRatio = s.displayMode === "remaining" ? ratio : 1 - ratio;
      if (s.alertBelowPct !== null && s.alertBelowPct > 0) {
        if (remRatio * 100 <= s.alertBelowPct) lowCount += 1;
      }
      if (s.unit === "usd") {
        usdCount += 1;
        usdRemaining +=
          s.displayMode === "remaining"
            ? val
            : Math.max(0, s.maxValue - val);
      }
    }
    return { usdRemaining, usdCount, lowCount };
  }, [services, draftValues]);

  const trackedCountLabel = useMemo(() => {
    if (services.length === 0) return "No custom AI services yet";
    return `${services.length} custom ${services.length === 1 ? "service" : "services"}`;
  }, [services.length]);

  return (
    <div className="tab-stack">
      <div className="section-toolbar">
        <div className="toolbar-meta">
          <span className="toolbar-title">Manual AI Arsenal</span>
          <span className="toolbar-sub">{trackedCountLabel}</span>
        </div>
        <div className="toolbar-right">
          {services.length > 0 && (
            <button
              type="button"
              className="mini-action-btn"
              onClick={() => setCompactView((v) => !v)}
              title={
                compactView ? "Switch to Expanded View" : "Switch to Compact View"
              }
            >
              {compactView ? <LayoutGrid size={13} /> : <List size={13} />}
            </button>
          )}
          <button
            type="button"
            className="primary-pill-btn"
            onClick={() => openCreate()}
          >
            <Plus size={13} />
            <span>Add Service</span>
          </button>
        </div>
      </div>

      {services.length === 0 && !drawerOpen && (
        <div className="manual-empty-panel">
          <div className="manual-empty-head">
            <Sparkles size={16} />
            <h3>Add your AI tools &amp; credit pools</h3>
          </div>
          <p className="manual-empty-copy">
            Quick-add a preset below or create a custom tracker. Scrub usage
            anytime with the interactive plasma slidebar, schedule auto-refills,
            or link OpenRouter &amp; DeepSeek API keys.
          </p>
          <div className="preset-grid">
            {PRESETS.map((preset) => (
              <button
                key={preset.label}
                type="button"
                className="preset-card"
                style={{ "--preset-accent": preset.accentColor } as React.CSSProperties}
                onClick={() => handleQuickPresetAdd(preset)}
              >
                <span className="preset-icon">
                  {renderServiceIcon(preset.iconKey, 13)}
                </span>
                <span className="preset-text">
                  <strong>{preset.label}</strong>
                  <small>{preset.subtitle}</small>
                </span>
                <Plus size={12} className="preset-plus" />
              </button>
            ))}
          </div>
        </div>
      )}

      {poolSummary && (poolSummary.usdCount > 0 || poolSummary.lowCount > 0) && (
        <div className="pool-summary-strip">
          {poolSummary.usdCount > 0 && (
            <span className="pool-stat-pill">
              <Wallet size={11} />
              <strong>${poolSummary.usdRemaining.toFixed(2)}</strong>
              <span>prepaid left</span>
            </span>
          )}
          {poolSummary.lowCount > 0 ? (
            <span className="pool-stat-pill is-warn">
              <AlertTriangle size={11} />
              <strong>{poolSummary.lowCount}</strong>
              <span>low balance</span>
            </span>
          ) : (
            <span className="pool-stat-pill is-ok">
              <span>All pools healthy</span>
            </span>
          )}
        </div>
      )}

      {services.map((svc, idx) => (
        <ManualServiceCard
          key={svc.id}
          svc={svc}
          index={idx}
          canReorder={services.length > 1}
          activeValue={
            draftValues[svc.id] !== undefined
              ? draftValues[svc.id]
              : svc.currentValue
          }
          compactView={compactView}
          pulseKey={pulseKeys[svc.id] ?? 0}
          syncing={syncingId === svc.id}
          isDragging={draggingId === svc.id}
          isDropTarget={
            dragOverId === svc.id && draggingId !== null && draggingId !== svc.id
          }
          isArmedDrag={armedDragId === svc.id}
          onArmDrag={setArmedDragId}
          onDragStartCard={handleDragStartCard}
          onDragOverCard={handleDragOverCard}
          onDragLeaveCard={handleDragLeaveCard}
          onDropCard={handleDropCard}
          onDragEndCard={handleDragEndCard}
          onMove={handleMove}
          onReset={handleResetService}
          onEdit={openEdit}
          onDelete={onDelete}
          onSync={handleSync}
          onSlideChange={handleSlideChange}
          onSlideCommit={handleSlideCommit}
        />
      ))}

      {drawerOpen && (
        <div className="drawer-backdrop" onClick={requestCloseDrawer}>
          <form
            className="drawer-sheet"
            onClick={(e) => e.stopPropagation()}
            onSubmit={handleSave}
          >
            <div className="drawer-header">
              <h3>{form.id ? "Edit AI Service" : "Add AI Service"}</h3>
              <button
                type="button"
                className="icon-ghost-btn"
                onClick={requestCloseDrawer}
                aria-label="Close drawer"
              >
                <X size={15} />
              </button>
            </div>

            {confirmDiscard && (
              <div className="drawer-discard-bar" role="alert">
                <span>Discard unsaved changes?</span>
                <div className="drawer-discard-actions">
                  <button
                    type="button"
                    className="ghost-btn is-xs"
                    onClick={() => setConfirmDiscard(false)}
                  >
                    Keep editing
                  </button>
                  <button
                    type="button"
                    className="danger-btn is-xs"
                    onClick={() => {
                      setConfirmDiscard(false);
                      setDrawerOpen(false);
                    }}
                  >
                    Discard
                  </button>
                </div>
              </div>
            )}

            {!form.id && (
              <div className="drawer-presets">
                {PRESETS.map((p) => (
                  <button
                    key={p.label}
                    type="button"
                    className="drawer-preset-chip"
                    onClick={() => openCreate(p)}
                  >
                    {p.label}
                  </button>
                ))}
              </div>
            )}

            <div className="form-grid">
              <label className="field">
                <span>Service Name</span>
                <input
                  type="text"
                  required
                  placeholder="e.g. Cursor, OpenRouter, Midjourney"
                  value={form.name}
                  onChange={(e) => setForm({ ...form, name: e.target.value })}
                />
              </label>

              <label className="field">
                <span>Plan / Pool Label</span>
                <input
                  type="text"
                  placeholder="e.g. Pro Plan, API Credits"
                  value={form.subtitle}
                  onChange={(e) =>
                    setForm({ ...form, subtitle: e.target.value })
                  }
                />
              </label>
            </div>

            <div className="form-grid">
              <label className="field">
                <span>Unit</span>
                <select
                  value={form.unit}
                  onChange={(e) => {
                    const nextUnit = e.target.value as ManualUnit;
                    const defaultMax =
                      nextUnit === "percent"
                        ? 100
                        : nextUnit === "usd"
                          ? 20
                          : nextUnit === "credits"
                            ? 1000
                            : 500;
                    setForm({
                      ...form,
                      unit: nextUnit,
                      maxValue: defaultMax,
                      currentValue: defaultMax,
                    });
                  }}
                >
                  <option value="percent">Percentage (%)</option>
                  <option value="credits">Credits (cr)</option>
                  <option value="usd">USD Budget ($)</option>
                  <option value="requests">Requests (req)</option>
                </select>
              </label>

              <label className="field">
                <span>Track Mode</span>
                <select
                  value={form.displayMode}
                  onChange={(e) =>
                    setForm({
                      ...form,
                      displayMode: e.target.value as ManualDisplayMode,
                    })
                  }
                >
                  <option value="remaining">Remaining Balance</option>
                  <option value="used">Amount Used</option>
                </select>
              </label>
            </div>

            <div className="form-grid">
              <label className="field">
                <span>Max Capacity</span>
                <input
                  type="number"
                  min={1}
                  step={form.unit === "usd" ? 0.5 : 1}
                  value={form.maxValue}
                  disabled={form.unit === "percent"}
                  onChange={(e) => {
                    const m = Math.max(1, parseFloat(e.target.value) || 1);
                    setForm({
                      ...form,
                      maxValue: m,
                      currentValue: Math.min(form.currentValue, m),
                    });
                  }}
                />
              </label>

              <label className="field">
                <span>Reset Label</span>
                <input
                  type="text"
                  placeholder="e.g. Monthly, 5h window"
                  value={form.resetLabel ?? ""}
                  onChange={(e) =>
                    setForm({ ...form, resetLabel: e.target.value })
                  }
                />
              </label>
            </div>

            <div className="field">
              <span>Initial Level (Slide to Set)</span>
              <ArsenalSlidebar
                value={form.currentValue}
                max={Math.max(1, form.maxValue)}
                unit={form.unit}
                displayMode={form.displayMode}
                accentColor={form.accentColor}
                alertThresholdPct={form.alertBelowPct}
                compact
                onChange={(v) => setForm({ ...form, currentValue: v })}
              />
            </div>

            {/* Structured Auto-Reset Schedule */}
            <div className="drawer-subpanel">
              <div className="drawer-subpanel-head">
                <CalendarClock size={12} />
                <span>Reset Schedule &amp; Horizon</span>
              </div>
              <div className="form-grid">
                <label className="field">
                  <span>Cadence</span>
                  <select
                    value={form.resetCadence ?? ""}
                    onChange={(e) =>
                      setForm({
                        ...form,
                        resetCadence: (e.target.value || null) as ResetCadence | null,
                      })
                    }
                  >
                    <option value="">None (Manual)</option>
                    <option value="daily">Daily</option>
                    <option value="weekly">Weekly</option>
                    <option value="monthly">Monthly</option>
                  </select>
                </label>

                <label className="field">
                  <span>Next Reset Date/Time</span>
                  <input
                    type="datetime-local"
                    value={isoToLocalDatetimeInput(form.nextResetAt)}
                    onChange={(e) =>
                      setForm({
                        ...form,
                        nextResetAt: localDatetimeInputToIso(e.target.value),
                      })
                    }
                  />
                </label>
              </div>
              {form.nextResetAt && (
                <label className="inline-check-row">
                  <input
                    type="checkbox"
                    checked={Boolean(form.autoResetEnabled)}
                    onChange={(e) =>
                      setForm({ ...form, autoResetEnabled: e.target.checked })
                    }
                  />
                  <span>Auto-refill balance when reset passes</span>
                </label>
              )}
            </div>

            {/* Optional Live API Balance Sync */}
            <div className="drawer-subpanel">
              <div className="drawer-subpanel-head">
                <KeyRound size={12} />
                <span>Live API Balance Sync (OS Keychain)</span>
              </div>
              <label className="field">
                <span>Provider API</span>
                <select
                  value={form.apiProvider ?? ""}
                  onChange={(e) =>
                    setForm({
                      ...form,
                      apiProvider: (e.target.value || null) as ManualApiProvider | null,
                    })
                  }
                >
                  <option value="">Manual Only</option>
                  <option value="openrouter">OpenRouter Credits API (USD)</option>
                  <option value="deepseek">DeepSeek Balance API (USD)</option>
                </select>
              </label>

              {form.apiProvider && form.id && (
                <div className="api-key-box">
                  <div className="path-input-row">
                    <input
                      type="password"
                      className="settings-input"
                      placeholder={
                        editingService?.hasApiKey
                          ? "API key stored in OS Keychain (enter to replace)"
                          : `Paste read-only ${form.apiProvider} API key...`
                      }
                      value={apiKeyDraft}
                      onChange={(e) => setApiKeyDraft(e.target.value)}
                    />
                    <button
                      type="button"
                      className="mini-save-btn"
                      disabled={savingApiKey || !apiKeyDraft.trim()}
                      onClick={handleSaveApiKeyOnly}
                    >
                      {savingApiKey ? "..." : "Store"}
                    </button>
                    {editingService?.hasApiKey && (
                      <button
                        type="button"
                        className="mini-save-btn is-danger-text"
                        disabled={savingApiKey}
                        onClick={handleClearApiKey}
                        title="Remove API key from OS Keychain"
                      >
                        Clear
                      </button>
                    )}
                  </div>
                </div>
              )}
              {form.apiProvider && !form.id && (
                <span className="drawer-hint">
                  Save this service first, then open Edit to store your API key
                  securely in OS Keychain / DPAPI.
                </span>
              )}
            </div>

            <div className="picker-row">
              <div className="field">
                <span>Icon</span>
                <div className="icon-picker">
                  {ICON_OPTIONS.map(({ key, Icon }) => (
                    <button
                      key={key}
                      type="button"
                      className={`pick-btn ${form.iconKey === key ? "is-active" : ""}`}
                      onClick={() => setForm({ ...form, iconKey: key })}
                    >
                      <Icon size={13} />
                    </button>
                  ))}
                </div>
              </div>

              <div className="field">
                <span>Accent</span>
                <div className="swatch-picker">
                  {ACCENT_SWATCHES.map((hex) => (
                    <button
                      key={hex}
                      type="button"
                      className={`swatch-btn ${form.accentColor === hex ? "is-active" : ""}`}
                      style={{ backgroundColor: hex }}
                      onClick={() => setForm({ ...form, accentColor: hex })}
                    />
                  ))}
                </div>
              </div>
            </div>

            <div className="form-grid">
              <label className="field">
                <span>Low-Balance Alert (%)</span>
                <input
                  type="number"
                  min={0}
                  max={95}
                  placeholder="Off (blank or 0)"
                  value={form.alertBelowPct ?? ""}
                  onChange={(e) => {
                    const raw = e.target.value.trim();
                    const parsed = raw ? parseInt(raw, 10) : 0;
                    setForm({
                      ...form,
                      alertBelowPct:
                        !Number.isNaN(parsed) && parsed > 0
                          ? Math.min(95, parsed)
                          : null,
                    });
                  }}
                />
              </label>

              <label className="field">
                <span>Notes (Optional)</span>
                <input
                  type="text"
                  placeholder="Billing note or reminder..."
                  value={form.notes}
                  onChange={(e) => setForm({ ...form, notes: e.target.value })}
                />
              </label>
            </div>

            <div className="drawer-footer">
              <button
                type="button"
                className="ghost-btn"
                onClick={requestCloseDrawer}
              >
                Cancel
              </button>
              <button
                type="submit"
                className="primary-pill-btn"
                disabled={saving || !form.name.trim()}
              >
                {saving
                  ? "Saving..."
                  : form.id
                    ? "Save Changes"
                    : "Add to Arsenal"}
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
};
