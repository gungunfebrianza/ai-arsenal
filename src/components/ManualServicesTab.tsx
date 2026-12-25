import React, { useEffect, useMemo, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  Bell,
  Bot,
  Cpu,
  Edit3,
  Flame,
  Globe,
  Layers,
  LayoutGrid,
  List,
  Plus,
  RotateCcw,
  Sparkles,
  Terminal,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import type {
  ManualDisplayMode,
  ManualService,
  ManualServiceInput,
  ManualUnit,
} from "../types";
import { ArsenalSlidebar } from "./ArsenalSlidebar";
import { RelativeTimeText } from "./ClockText";

interface ManualServicesTabProps {
  services: ManualService[];
  onUpsert: (input: ManualServiceInput) => Promise<void>;
  onUpdateValue: (id: string, value: number) => Promise<void>;
  onReorder: (orderedIds: string[]) => Promise<void>;
  onDelete: (id: string) => Promise<void>;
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
  notes: "",
  alertBelowPct: 20,
};

export const ManualServicesTab: React.FC<ManualServicesTabProps> = ({
  services,
  onUpsert,
  onUpdateValue,
  onReorder,
  onDelete,
}) => {
  const [draftValues, setDraftValues] = useState<Record<string, number>>({});
  const [pulseKeys, setPulseKeys] = useState<Record<string, number>>({});
  const [compactView, setCompactView] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [form, setForm] = useState<ManualServiceInput>(DEFAULT_FORM);
  const [saving, setSaving] = useState(false);

  // Escape closes the drawer without hiding the flyout window
  useEffect(() => {
    if (!drawerOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        setDrawerOpen(false);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [drawerOpen]);

  const openCreate = (preset?: ServicePreset) => {
    if (preset) {
      setForm({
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
        notes: "",
        alertBelowPct: 20,
      });
    } else {
      setForm({ ...DEFAULT_FORM });
    }
    setDrawerOpen(true);
  };

  const openEdit = (svc: ManualService) => {
    setForm({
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
      notes: svc.notes,
      alertBelowPct: svc.alertBelowPct,
    });
    setDrawerOpen(true);
  };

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
      setDrawerOpen(false);
    } finally {
      setSaving(false);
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
      notes: "",
      alertBelowPct: 20,
    });
  };

  const handleSlideChange = (id: string, val: number) => {
    setDraftValues((prev) => ({ ...prev, [id]: val }));
  };

  const handleSlideCommit = async (id: string, val: number) => {
    setDraftValues((prev) => ({ ...prev, [id]: val }));
    await onUpdateValue(id, val);
    setDraftValues((prev) => {
      const next = { ...prev };
      delete next[id];
      return next;
    });
  };

  const handleResetService = async (svc: ManualService) => {
    const target = svc.displayMode === "remaining" ? svc.maxValue : 0;
    setPulseKeys((prev) => ({ ...prev, [svc.id]: (prev[svc.id] ?? 0) + 1 }));
    await handleSlideCommit(svc.id, target);
  };

  const handleMove = async (index: number, dir: -1 | 1) => {
    const nextIdx = index + dir;
    if (nextIdx < 0 || nextIdx >= services.length) return;
    const ids = services.map((s) => s.id);
    const [moved] = ids.splice(index, 1);
    ids.splice(nextIdx, 0, moved);
    await onReorder(ids);
  };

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
            <h3>Add your AI tools & credit pools</h3>
          </div>
          <p className="manual-empty-copy">
            Quick-add a preset below or create a custom tracker. Scrub usage
            anytime with the interactive plasma slidebar.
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

      {services.map((svc, idx) => {
        const activeValue =
          draftValues[svc.id] !== undefined
            ? draftValues[svc.id]
            : svc.currentValue;
        return (
          <article
            key={svc.id}
            className={`manual-card ${compactView ? "is-compact-card" : ""}`}
            style={{ "--card-accent": svc.accentColor } as React.CSSProperties}
          >
            <div className="manual-card-head">
              <div className="manual-card-identity">
                <div className="manual-icon-badge">
                  {renderServiceIcon(svc.iconKey, 14)}
                </div>
                <div className="manual-titles">
                  <div className="manual-name-row">
                    <h3>{svc.name}</h3>
                    {svc.resetLabel && (
                      <span className="manual-reset-tag">{svc.resetLabel}</span>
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
                      {svc.subtitle || "Manual tracker"} · updated{" "}
                      <RelativeTimeText isoTime={svc.updatedAt} />
                    </p>
                  )}
                </div>
              </div>

              <div className="manual-card-actions">
                {services.length > 1 && (
                  <>
                    <button
                      type="button"
                      className="icon-ghost-btn"
                      disabled={idx === 0}
                      onClick={() => handleMove(idx, -1)}
                      title="Move up"
                    >
                      <ArrowUp size={11} />
                    </button>
                    <button
                      type="button"
                      className="icon-ghost-btn"
                      disabled={idx === services.length - 1}
                      onClick={() => handleMove(idx, 1)}
                      title="Move down"
                    >
                      <ArrowDown size={11} />
                    </button>
                  </>
                )}
                <button
                  type="button"
                  className="icon-ghost-btn"
                  onClick={() => handleResetService(svc)}
                  title={
                    svc.displayMode === "remaining"
                      ? "Refill to 100%"
                      : "Reset usage to 0"
                  }
                >
                  <RotateCcw size={12} />
                </button>
                <button
                  type="button"
                  className="icon-ghost-btn"
                  onClick={() => openEdit(svc)}
                  title="Edit service"
                >
                  <Edit3 size={12} />
                </button>
                <button
                  type="button"
                  className="icon-ghost-btn is-danger"
                  onClick={() => onDelete(svc.id)}
                  title="Delete service"
                >
                  <Trash2 size={12} />
                </button>
              </div>
            </div>

            <ArsenalSlidebar
              value={activeValue}
              max={svc.maxValue}
              unit={svc.unit}
              displayMode={svc.displayMode}
              accentColor={svc.accentColor}
              compact={compactView}
              pulseKey={pulseKeys[svc.id] ?? 0}
              onChange={(next) => handleSlideChange(svc.id, next)}
              onCommit={(finalVal) => handleSlideCommit(svc.id, finalVal)}
            />

            {!compactView && svc.notes && (
              <p className="manual-note">{svc.notes}</p>
            )}
          </article>
        );
      })}

      {drawerOpen && (
        <div className="drawer-backdrop" onClick={() => setDrawerOpen(false)}>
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
                onClick={() => setDrawerOpen(false)}
              >
                <X size={15} />
              </button>
            </div>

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
                <span>Reset Cycle</span>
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
                compact
                onChange={(v) => setForm({ ...form, currentValue: v })}
              />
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
                onClick={() => setDrawerOpen(false)}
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
