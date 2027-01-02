import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  AlertTriangle,
  Bell,
  BellOff,
  BellRing,
  Bot,
  CalendarClock,
  Check,
  Clapperboard,
  Clock,
  Coins,
  Cpu,
  Edit3,
  ExternalLink,
  Film,
  Flame,
  Gem,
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
  TrendingDown,
  Wallet,
  X,
  Zap,
} from "lucide-react";
import { openExternalUrl } from "../api";
import type {
  ManualApiProvider,
  ManualDisplayMode,
  ManualService,
  ManualServiceInput,
  ManualUnit,
  ResetCadence,
} from "../types";
import { formatUnitValue, isCycleMuted } from "../utils/format";
import { keyStoreName } from "../utils/platform";
import { ArsenalSlidebar } from "./ArsenalSlidebar";
import {
  ClaudeBrandIcon,
  CursorBrandIcon,
  DeepSeekBrandIcon,
  GeminiBrandIcon,
  GoogleFlowIcon,
  HiggsfieldIcon,
  MidjourneyBrandIcon,
  OpenAIBrandIcon,
  OpenRouterBrandIcon,
  PerplexityBrandIcon,
} from "./BrandIcons";
import {
  CountdownText,
  RelativeTimeText,
  useMinuteClockMs,
} from "./ClockText";

interface ManualServicesTabProps {
  services: ManualService[];
  focusedServiceId?: string | null;
  onClearFocusedService?: () => void;
  // Resolve `true` on success; on failure the parent has already shown the error.
  onUpsert: (input: ManualServiceInput) => Promise<boolean>;
  onUpdateValue: (id: string, value: number) => Promise<void>;
  onRenew: (id: string) => Promise<void>;
  mutedResetCycles: Record<string, number>;
  onToggleMuteCycle: (bucketId: string, resetIso: string) => void;
  onReorder: (orderedIds: string[]) => Promise<void>;
  onDelete: (service: ManualService, index: number) => Promise<void>;
  onSetApiKey: (serviceId: string, apiKey: string) => Promise<boolean>;
  onSyncService: (serviceId: string) => Promise<void>;
}

type PresetCategory = "all" | "video" | "balances" | "coding";
type VaultFilter = "all" | "expiring" | "balances" | "credits";

interface ServicePreset {
  label: string;
  category: Exclude<PresetCategory, "all">;
  name: string;
  subtitle: string;
  iconKey: string;
  accentColor: string;
  unit: ManualUnit;
  displayMode: ManualDisplayMode;
  maxValue: number;
  resetLabel: string;
  defaultResetDays?: number;
  remindBeforeReset: boolean;
  reminderLeadHours: number;
  dashboardUrl: string;
  staleCheckinDays: number | null;
  autoRenewPrompt: boolean;
  resetCadence?: ResetCadence | null;
  apiProvider?: ManualApiProvider | null;
}

function isoDateOffsetDays(days: number): string {
  const d = new Date();
  d.setDate(d.getDate() + days);
  d.setHours(23, 59, 0, 0);
  return d.toISOString();
}

function isoEndOfMonth(): string {
  const now = new Date();
  const end = new Date(now.getFullYear(), now.getMonth() + 1, 0, 23, 59, 0, 0);
  if (end.getTime() <= now.getTime()) {
    const nextEnd = new Date(
      now.getFullYear(),
      now.getMonth() + 2,
      0,
      23,
      59,
      0,
      0,
    );
    return nextEnd.toISOString();
  }
  return end.toISOString();
}

function isoFirstOfNextMonth(): string {
  const now = new Date();
  const next = new Date(now.getFullYear(), now.getMonth() + 1, 1, 23, 59, 0, 0);
  return next.toISOString();
}

const CADENCE_STEP: Record<ResetCadence, string> = {
  daily: "+1 day",
  weekly: "+1 wk",
  monthly: "+1 mo",
};

function cadenceStep(cadence: ResetCadence | null | undefined): string {
  return CADENCE_STEP[cadence ?? "monthly"];
}

const PRESETS: ServicePreset[] = [
  {
    label: "Google Flow",
    category: "video",
    name: "Google Flow",
    subtitle: "Veo Video Credits",
    iconKey: "google-flow",
    accentColor: "#38bdf8",
    unit: "credits",
    displayMode: "remaining",
    maxValue: 1000,
    resetLabel: "Monthly credits",
    defaultResetDays: 30,
    remindBeforeReset: true,
    reminderLeadHours: 72,
    dashboardUrl: "https://labs.google/fx/tools/flow",
    staleCheckinDays: null,
    autoRenewPrompt: true,
  },
  {
    label: "Higgsfield AI",
    category: "video",
    name: "Higgsfield AI",
    subtitle: "Cinema Video Credits",
    iconKey: "higgsfield",
    accentColor: "#f43f5e",
    unit: "credits",
    displayMode: "remaining",
    maxValue: 600,
    resetLabel: "Monthly credits",
    defaultResetDays: 30,
    remindBeforeReset: true,
    reminderLeadHours: 72,
    dashboardUrl: "https://higgsfield.ai",
    staleCheckinDays: null,
    autoRenewPrompt: true,
  },
  {
    label: "Claude API $",
    category: "balances",
    name: "Claude API",
    subtitle: "Anthropic Balance",
    iconKey: "claude",
    accentColor: "#f59e0b",
    unit: "usd",
    displayMode: "remaining",
    maxValue: 50,
    resetLabel: "Prepaid balance",
    remindBeforeReset: false,
    reminderLeadHours: 24,
    dashboardUrl: "https://console.anthropic.com/settings/billing",
    staleCheckinDays: 7,
    autoRenewPrompt: false,
  },
  {
    label: "OpenAI API $",
    category: "balances",
    name: "OpenAI API",
    subtitle: "OpenAI Credit Balance",
    iconKey: "openai",
    accentColor: "#10b981",
    unit: "usd",
    displayMode: "remaining",
    maxValue: 50,
    resetLabel: "Prepaid balance",
    remindBeforeReset: false,
    reminderLeadHours: 24,
    dashboardUrl: "https://platform.openai.com/settings/organization/billing/overview",
    staleCheckinDays: 7,
    autoRenewPrompt: false,
  },
  {
    label: "DeepSeek $",
    category: "balances",
    name: "DeepSeek API",
    subtitle: "API Credit Pool",
    iconKey: "deepseek",
    accentColor: "#3b82f6",
    unit: "usd",
    displayMode: "remaining",
    maxValue: 20,
    resetLabel: "No expiry",
    remindBeforeReset: false,
    reminderLeadHours: 24,
    dashboardUrl: "https://platform.deepseek.com/usage",
    staleCheckinDays: 7,
    autoRenewPrompt: false,
    apiProvider: "deepseek",
  },
  {
    label: "Gemini API $",
    category: "balances",
    name: "Gemini API",
    subtitle: "Google AI Balance",
    iconKey: "gemini",
    accentColor: "#a855f7",
    unit: "usd",
    displayMode: "remaining",
    maxValue: 50,
    resetLabel: "Prepaid / GCP",
    remindBeforeReset: false,
    reminderLeadHours: 24,
    dashboardUrl: "https://aistudio.google.com/app/plan_information",
    staleCheckinDays: 7,
    autoRenewPrompt: false,
  },
  {
    label: "Cursor Pro",
    category: "coding",
    name: "Cursor",
    subtitle: "Fast Premium Requests",
    iconKey: "cursor",
    accentColor: "#06b6d4",
    unit: "requests",
    displayMode: "remaining",
    maxValue: 500,
    resetLabel: "Monthly cycle",
    defaultResetDays: 30,
    remindBeforeReset: true,
    reminderLeadHours: 72,
    dashboardUrl: "https://cursor.com/settings",
    staleCheckinDays: null,
    autoRenewPrompt: true,
    resetCadence: "monthly",
  },
  {
    label: "OpenRouter $",
    category: "balances",
    name: "OpenRouter",
    subtitle: "Unified API Balance",
    iconKey: "openrouter",
    accentColor: "#8b5cf6",
    unit: "usd",
    displayMode: "remaining",
    maxValue: 50,
    resetLabel: "Prepaid balance",
    remindBeforeReset: false,
    reminderLeadHours: 24,
    dashboardUrl: "https://openrouter.ai/credits",
    staleCheckinDays: 7,
    autoRenewPrompt: false,
    apiProvider: "openrouter",
  },
  {
    label: "Midjourney",
    category: "video",
    name: "Midjourney",
    subtitle: "Fast GPU Minutes",
    iconKey: "midjourney",
    accentColor: "#ec4899",
    unit: "credits",
    displayMode: "remaining",
    maxValue: 900,
    resetLabel: "Monthly renewal",
    defaultResetDays: 30,
    remindBeforeReset: true,
    reminderLeadHours: 72,
    dashboardUrl: "https://www.midjourney.com/account",
    staleCheckinDays: null,
    autoRenewPrompt: true,
    resetCadence: "monthly",
  },
  {
    label: "Perplexity Pro",
    category: "coding",
    name: "Perplexity",
    subtitle: "Pro Search Quota",
    iconKey: "perplexity",
    accentColor: "#14b8a6",
    unit: "percent",
    displayMode: "remaining",
    maxValue: 100,
    resetLabel: "Daily rolling",
    remindBeforeReset: false,
    reminderLeadHours: 24,
    dashboardUrl: "https://www.perplexity.ai/settings/account",
    staleCheckinDays: null,
    autoRenewPrompt: false,
    resetCadence: "daily",
  },
];

const ACCENT_SWATCHES = [
  "#10b981",
  "#38bdf8",
  "#06b6d4",
  "#3b82f6",
  "#a855f7",
  "#ec4899",
  "#f43f5e",
  "#f59e0b",
];

const ICON_OPTIONS: {
  key: string;
  label: string;
  Icon: React.ComponentType<{ size?: number }>;
}[] = [
  { key: "google-flow", label: "Google Flow", Icon: GoogleFlowIcon },
  { key: "higgsfield", label: "Higgsfield AI", Icon: HiggsfieldIcon },
  { key: "claude", label: "Claude", Icon: ClaudeBrandIcon },
  { key: "openai", label: "OpenAI", Icon: OpenAIBrandIcon },
  { key: "deepseek", label: "DeepSeek", Icon: DeepSeekBrandIcon },
  { key: "gemini", label: "Gemini", Icon: GeminiBrandIcon },
  { key: "cursor", label: "Cursor", Icon: CursorBrandIcon },
  { key: "openrouter", label: "OpenRouter", Icon: OpenRouterBrandIcon },
  { key: "midjourney", label: "Midjourney", Icon: MidjourneyBrandIcon },
  { key: "perplexity", label: "Perplexity", Icon: PerplexityBrandIcon },
  { key: "film", label: "Video", Icon: Film },
  { key: "clapperboard", label: "Cinema", Icon: Clapperboard },
  { key: "gem", label: "Gem", Icon: Gem },
  { key: "wallet", label: "Wallet", Icon: Wallet },
  { key: "sparkles", label: "Sparkles", Icon: Sparkles },
  { key: "bot", label: "Bot", Icon: Bot },
  { key: "terminal", label: "Terminal", Icon: Terminal },
  { key: "zap", label: "Zap", Icon: Zap },
  { key: "cpu", label: "CPU", Icon: Cpu },
  { key: "flame", label: "Flame", Icon: Flame },
  { key: "globe", label: "Globe", Icon: Globe },
  { key: "layers", label: "Layers", Icon: Layers },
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
  unit: "credits",
  displayMode: "remaining",
  currentValue: 0,
  maxValue: 1000,
  resetLabel: "Monthly",
  resetAt: null,
  remindBeforeReset: true,
  reminderLeadHours: 72,
  dashboardUrl: null,
  staleCheckinDays: null,
  autoRenewPrompt: true,
  resetCadence: null,
  nextResetAt: null,
  autoResetEnabled: false,
  apiProvider: null,
  notes: "",
  alertBelowPct: 20,
};

interface ManualServiceCardProps {
  svc: ManualService;
  /** Reminders are off for the current reset. */
  cycleMuted: boolean;
  onToggleMuteCycle: (bucketId: string, resetIso: string) => void;
  index: number;
  canReorder: boolean;
  activeValue: number;
  compactView: boolean;
  pulseKey: number;
  highlighted: boolean;
  nowMs: number;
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
    cycleMuted,
    onToggleMuteCycle,
    index,
    canReorder,
    activeValue,
    compactView,
    pulseKey,
    highlighted,
    nowMs,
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
    const cardRef = useRef<HTMLElement>(null);

    useEffect(() => {
      if (highlighted && cardRef.current) {
        cardRef.current.scrollIntoView({ behavior: "smooth", block: "center" });
      }
    }, [highlighted]);

    const effectiveResetAt = svc.resetAt ?? svc.nextResetAt ?? null;
    const resetInfo = useMemo(() => {
      if (!effectiveResetAt) return null;
      const ts = Date.parse(effectiveResetAt);
      if (Number.isNaN(ts)) return null;
      const secsLeft = Math.floor((ts - nowMs) / 1000);
      const leadSecs = Math.max(24, svc.reminderLeadHours || 24) * 3_600;
      return {
        expired: secsLeft <= 0,
        expiringSoon: secsLeft > 0 && secsLeft <= leadSecs && svc.remindBeforeReset,
        secsLeft,
      };
    }, [effectiveResetAt, svc.remindBeforeReset, svc.reminderLeadHours, nowMs]);

    const isStale = useMemo(() => {
      if (!svc.staleCheckinDays || svc.staleCheckinDays <= 0) return false;
      const ts = Date.parse(svc.updatedAt);
      if (Number.isNaN(ts)) return false;
      return nowMs - ts >= svc.staleCheckinDays * 86_400_000;
    }, [svc.staleCheckinDays, svc.updatedAt, nowMs]);

    const spentThisMonth = svc.spentThisMonth ?? 0;

    return (
      <article
        ref={cardRef}
        className={`manual-card ${compactView ? "is-compact-card" : ""} ${resetInfo?.expiringSoon ? "is-expiring-soon" : ""} ${highlighted ? "is-highlighted" : ""} ${isDragging ? "is-card-dragging" : ""} ${isDropTarget ? "is-drop-target" : ""}`}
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
                {effectiveResetAt && resetInfo ? (
                  <button
                    type="button"
                    className={`manual-countdown-tag ${resetInfo.expiringSoon && !cycleMuted ? "is-urgent" : resetInfo.expired ? "is-expired" : ""}`}
                    disabled={!svc.remindBeforeReset || resetInfo.expired}
                    aria-pressed={cycleMuted}
                    onClick={() =>
                      onToggleMuteCycle(`manual:${svc.id}`, effectiveResetAt)
                    }
                    title={
                      cycleMuted
                        ? "Reminders muted until this reset — click to turn back on"
                        : svc.remindBeforeReset
                        ? `${svc.reminderLeadHours || 24}h / 12h / hourly reset reminder armed — click to mute for this reset`
                        : "Scheduled reset date (reminders muted)"
                    }
                  >
                    {cycleMuted ? (
                      <BellOff size={9} />
                    ) : resetInfo.expiringSoon ? (
                      <BellRing size={9} />
                    ) : (
                      <Clock size={9} />
                    )}
                    {resetInfo.expired ? (
                      <span>Renew</span>
                    ) : (
                      <CountdownText isoTime={effectiveResetAt} compact />
                    )}
                  </button>
                ) : (
                  svc.resetLabel && (
                    <span className="manual-reset-tag">{svc.resetLabel}</span>
                  )
                )}
                {svc.apiProvider && svc.hasApiKey && (
                  <span
                    className="manual-live-tag"
                    title={`Live balance sync enabled (${svc.apiProvider})`}
                  >
                    API
                  </span>
                )}
                {isStale && (
                  <span
                    className="manual-stale-tag"
                    title={`Not updated in ${svc.staleCheckinDays}+ days — check billing page`}
                  >
                    Check in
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
                  {svc.subtitle || "Manual tracker"} · updated{" "}
                  <RelativeTimeText isoTime={svc.updatedAt} />
                  {spentThisMonth > 0 && (
                    <span className="manual-spent-inline">
                      {" · "}
                      <TrendingDown size={9} style={{ verticalAlign: "-1px" }} />{" "}
                      {formatUnitValue(spentThisMonth, svc.unit, svc.currency)}/mo
                    </span>
                  )}
                </p>
              )}
            </div>
          </div>

          <div className="manual-action-capsule">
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
            {svc.dashboardUrl && (
              <button
                type="button"
                className="icon-ghost-btn"
                onClick={() => openExternalUrl(svc.dashboardUrl!).catch(() => {})}
                title={`Open ${svc.name} billing / credits page`}
              >
                <ExternalLink size={12} />
              </button>
            )}
            <button
              type="button"
              className="icon-ghost-btn"
              onClick={() => onReset(svc)}
              title={
                svc.resetAt
                  ? `Refill & roll reset date ${cadenceStep(svc.resetCadence)}`
                  : svc.displayMode === "remaining"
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
              title="Edit service & reminders"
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

        {resetInfo?.expired && svc.autoRenewPrompt && (
          <div className="renew-prompt-bar">
            <span>
              {svc.displayMode === "used" ? (
                <>
                  Cycle ended · Reset {svc.name} usage to <strong>0</strong>?
                </>
              ) : (
                <>
                  Cycle ended · Refill {svc.name} to{" "}
                  <strong>{formatUnitValue(svc.maxValue, svc.unit, svc.currency)}</strong>?
                </>
              )}
            </span>
            <button
              type="button"
              className="renew-prompt-btn"
              onClick={() => onReset(svc)}
            >
              <RotateCcw size={10} />
              <span>Renew {cadenceStep(svc.resetCadence)}</span>
            </button>
          </div>
        )}

        <ArsenalSlidebar
          itemId={svc.id}
          value={activeValue}
          max={svc.maxValue}
          unit={svc.unit}
          currency={svc.currency}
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
  focusedServiceId = null,
  onClearFocusedService,
  onUpsert,
  onUpdateValue,
  onRenew,
  mutedResetCycles,
  onToggleMuteCycle,
  onReorder,
  onDelete,
  onSetApiKey,
  onSyncService,
}) => {
  const nowMs = useMinuteClockMs();
  const [draftValues, setDraftValues] = useState<Record<string, number>>({});
  const [pulseKeys, setPulseKeys] = useState<Record<string, number>>({});
  const [compactView, setCompactView] = useState(false);
  const [showPresetsShelf, setShowPresetsShelf] = useState(false);
  const [presetCat, setPresetCat] = useState<PresetCategory>("all");
  const [vaultFilter, setVaultFilter] = useState<VaultFilter>("all");
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [form, setForm] = useState<ManualServiceInput>(DEFAULT_FORM);
  const [editingSpentThisMonth, setEditingSpentThisMonth] = useState(0);
  const initialFormSnapshotRef = useRef<string>("");
  /** Text of the balance field; empty until the user enters a real number. */
  const [balanceDraft, setBalanceDraft] = useState("");
  const balanceInputRef = useRef<HTMLInputElement>(null);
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
    if (!focusedServiceId) return;
    setVaultFilter("all");
    const t = window.setTimeout(() => onClearFocusedService?.(), 2200);
    return () => window.clearTimeout(t);
  }, [focusedServiceId, onClearFocusedService]);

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
    setEditingSpentThisMonth(0);
    const nextForm: ManualServiceInput = preset
      ? {
          id: null,
          name: preset.name,
          subtitle: preset.subtitle,
          iconKey: preset.iconKey,
          accentColor: preset.accentColor,
          unit: preset.unit,
          displayMode: preset.displayMode,
          currentValue: 0,
          maxValue: preset.maxValue,
          resetLabel: preset.resetLabel,
          resetAt: preset.defaultResetDays
            ? isoDateOffsetDays(preset.defaultResetDays)
            : null,
          remindBeforeReset: preset.remindBeforeReset,
          reminderLeadHours: preset.reminderLeadHours,
          dashboardUrl: preset.dashboardUrl,
          staleCheckinDays: preset.staleCheckinDays,
          autoRenewPrompt: preset.autoRenewPrompt,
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
    setBalanceDraft("");
    setApiKeyDraft("");
    setConfirmDiscard(false);
    setDrawerOpen(true);
    if (preset) {
      window.requestAnimationFrame(() => balanceInputRef.current?.focus());
    }
  }, []);

  const openEdit = useCallback((svc: ManualService) => {
    setEditingSpentThisMonth(svc.spentThisMonth ?? 0);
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
      resetAt: svc.resetAt,
      remindBeforeReset: svc.remindBeforeReset,
      reminderLeadHours: svc.reminderLeadHours ?? 24,
      dashboardUrl: svc.dashboardUrl ?? null,
      staleCheckinDays: svc.staleCheckinDays ?? null,
      autoRenewPrompt: svc.autoRenewPrompt ?? true,
      resetAnchorDay: svc.resetAnchorDay ?? null,
      resetSpentThisMonth: false,
      resetCadence: svc.resetCadence ?? null,
      nextResetAt: svc.nextResetAt ?? null,
      autoResetEnabled: Boolean(svc.autoResetEnabled),
      apiProvider: svc.apiProvider ?? null,
      notes: svc.notes,
      alertBelowPct: svc.alertBelowPct,
    };
    initialFormSnapshotRef.current = JSON.stringify(nextForm);
    setForm(nextForm);
    setBalanceDraft(String(svc.currentValue));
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
      const saved = await onUpsert({
        ...form,
        maxValue: Math.max(1, form.maxValue),
        currentValue: Math.max(
          0,
          Math.min(Math.max(1, form.maxValue), form.currentValue),
        ),
        resetLabel: form.resetLabel?.trim() ? form.resetLabel.trim() : null,
        resetAt: form.resetAt?.trim() ? form.resetAt.trim() : null,
        dashboardUrl: form.dashboardUrl?.trim()
          ? form.dashboardUrl.trim()
          : null,
      });
      // On failure the error toast is already shown: keep the drawer and the
      // user's input, and don't store a key for a card that wasn't saved (EXT-030).
      if (!saved) return;
      if (form.id && form.apiProvider && apiKeyDraft.trim()) {
        if (!(await onSetApiKey(form.id, apiKeyDraft.trim()))) return;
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
        const saved = await onUpsert({
          ...form,
          maxValue: Math.max(1, form.maxValue),
          currentValue: Math.max(
            0,
            Math.min(Math.max(1, form.maxValue), form.currentValue),
          ),
          resetLabel: form.resetLabel?.trim() ? form.resetLabel.trim() : null,
          resetAt: form.resetAt?.trim() ? form.resetAt.trim() : null,
          dashboardUrl: form.dashboardUrl?.trim()
            ? form.dashboardUrl.trim()
            : null,
        });
        // Don't store a key for a provider choice that failed to save.
        if (!saved) return;
      }
      if (await onSetApiKey(form.id, apiKeyDraft.trim())) {
        setApiKeyDraft("");
      }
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

  const handleQuickPresetClick = (preset: ServicePreset) => {
    // Guard against duplicate cards: clicking an already-tracked preset opens it for editing
    const existing = services.find(
      (s) => s.name.trim().toLowerCase() === preset.name.trim().toLowerCase(),
    );
    if (existing) {
      openEdit(existing);
      return;
    }
    // Never save made-up numbers: the drawer asks for the real balance first
    openCreate(preset);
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
      setPulseKeys((prev) => ({
        ...prev,
        [svc.id]: (prev[svc.id] ?? 0) + 1,
      }));
      if (svc.resetAt || svc.nextResetAt) {
        await onRenew(svc.id);
      } else {
        await handleSlideCommit(svc.id, target);
      }
    },
    [handleSlideCommit, onRenew],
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
    [onReorder, services],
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
    [onReorder, services],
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

  const existingNames = useMemo(
    () => new Set(services.map((s) => s.name.trim().toLowerCase())),
    [services],
  );

  const visiblePresets = useMemo(
    () =>
      presetCat === "all"
        ? PRESETS
        : PRESETS.filter((p) => p.category === presetCat),
    [presetCat],
  );

  const poolSummary = useMemo(() => {
    if (services.length === 0) return null;
    let usdRemaining = 0;
    let usdSpentMonth = 0;
    let usdCount = 0;
    let creditsRemaining = 0;
    let creditsCount = 0;
    let expiringCount = 0;
    let lowCount = 0;
    for (const s of services) {
      const val =
        draftValues[s.id] !== undefined ? draftValues[s.id] : s.currentValue;
      const ratio = Math.max(0, Math.min(1, val / Math.max(1, s.maxValue)));
      const remRatio = s.displayMode === "remaining" ? ratio : 1 - ratio;
      if (s.alertBelowPct !== null && s.alertBelowPct > 0) {
        if (remRatio * 100 <= s.alertBelowPct) lowCount += 1;
      }
      if (s.unit === "usd" && !s.currency) {
        usdCount += 1;
        usdSpentMonth += s.spentThisMonth ?? 0;
        usdRemaining +=
          s.displayMode === "remaining"
            ? val
            : Math.max(0, s.maxValue - val);
      } else if (s.unit === "credits") {
        creditsCount += 1;
        creditsRemaining +=
          s.displayMode === "remaining"
            ? val
            : Math.max(0, s.maxValue - val);
      }
      if (s.resetAt && s.remindBeforeReset && remRatio > 0.01) {
        const ts = Date.parse(s.resetAt);
        if (!Number.isNaN(ts)) {
          const secs = (ts - nowMs) / 1000;
          if (secs > 0 && secs <= 7 * 86_400) expiringCount += 1;
        }
      }
    }
    return {
      usdRemaining,
      usdSpentMonth,
      usdCount,
      creditsRemaining,
      creditsCount,
      expiringCount,
      lowCount,
    };
  }, [services, draftValues, nowMs]);

  const filteredServices = useMemo(() => {
    if (vaultFilter === "all") return services;
    return services.filter((s) => {
      if (vaultFilter === "balances") return s.unit === "usd";
      if (vaultFilter === "credits")
        return s.unit === "credits" || s.unit === "requests";
      if (vaultFilter === "expiring") {
        if (!s.resetAt) return false;
        const ts = Date.parse(s.resetAt);
        return !Number.isNaN(ts) && ts - nowMs <= 7 * 86_400_000;
      }
      return true;
    });
  }, [services, vaultFilter, nowMs]);

  const trackedCountLabel = useMemo(() => {
    if (services.length === 0) return "Track Flow, Higgsfield & API balances";
    return `${services.length} tracked · reminders armed`;
  }, [services.length]);

  return (
    <div className="tab-stack">
      <div className="section-toolbar">
        <div className="toolbar-meta">
          <span className="toolbar-title">AI Credit Vault</span>
          <span className="toolbar-sub">{trackedCountLabel}</span>
        </div>
        <div className="toolbar-right">
          {services.length > 0 && (
            <>
              <button
                type="button"
                className={`mini-action-btn ${showPresetsShelf ? "is-active-soft" : ""}`}
                onClick={() => setShowPresetsShelf((v) => !v)}
                title="Quick-add popular AI tools & API balances"
              >
                <Sparkles size={13} />
              </button>
              <button
                type="button"
                className="mini-action-btn"
                onClick={() => setCompactView((v) => !v)}
                title={
                  compactView
                    ? "Switch to Expanded View"
                    : "Switch to Compact View"
                }
              >
                {compactView ? <LayoutGrid size={13} /> : <List size={13} />}
              </button>
            </>
          )}
          <button
            type="button"
            className="primary-pill-btn"
            onClick={() => openCreate()}
          >
            <Plus size={13} />
            <span>Add Tool</span>
          </button>
        </div>
      </div>

      {(services.length === 0 || showPresetsShelf) && !drawerOpen && (
        <div className="manual-empty-panel">
          <div className="manual-empty-head">
            <Sparkles size={15} />
            <h3>
              {services.length === 0
                ? "Stack your AI credits & API balances"
                : "Quick-Add AI Tools & Balances"}
            </h3>
            {services.length > 0 && (
              <button
                type="button"
                className="icon-ghost-btn"
                style={{ marginLeft: "auto" }}
                onClick={() => setShowPresetsShelf(false)}
                aria-label="Close quick presets"
              >
                <X size={13} />
              </button>
            )}
          </div>
          <p className="manual-empty-copy">
            Pick a tool and enter your balance. Google Flow, Higgsfield AI,
            Claude, OpenAI, DeepSeek, and Gemini come with expiry alerts, check-in nudges, auto-refills, and live
            OpenRouter/DeepSeek API key sync.
          </p>

          <div className="preset-cat-row">
            {(
              [
                { id: "all", label: "All" },
                { id: "video", label: "Video & Gen" },
                { id: "balances", label: "API Balances $" },
                { id: "coding", label: "Coding" },
              ] as { id: PresetCategory; label: string }[]
            ).map((c) => (
              <button
                key={c.id}
                type="button"
                className={`preset-cat-pill ${presetCat === c.id ? "is-active" : ""}`}
                onClick={() => setPresetCat(c.id)}
              >
                {c.label}
              </button>
            ))}
          </div>

          <div className="preset-grid">
            {visiblePresets.map((preset) => {
              const alreadyAdded = existingNames.has(
                preset.name.trim().toLowerCase(),
              );
              return (
                <button
                  key={preset.label}
                  type="button"
                  className={`preset-card ${alreadyAdded ? "is-added" : ""}`}
                  style={
                    {
                      "--preset-accent": preset.accentColor,
                    } as React.CSSProperties
                  }
                  onClick={() => handleQuickPresetClick(preset)}
                  title={
                    alreadyAdded
                      ? `${preset.name} already in Vault — click to edit`
                      : preset.remindBeforeReset
                        ? `Add ${preset.name} with ${preset.reminderLeadHours}h expiry reminders`
                        : `Add ${preset.name} with low-balance & check-in alerts`
                  }
                >
                  <span className="preset-icon">
                    {renderServiceIcon(preset.iconKey, 13)}
                  </span>
                  <span className="preset-text">
                    <strong>{preset.label}</strong>
                    <small>{preset.subtitle}</small>
                  </span>
                  {alreadyAdded ? (
                    <Check size={12} className="preset-check" />
                  ) : (
                    <Plus size={12} className="preset-plus" />
                  )}
                </button>
              );
            })}
          </div>
        </div>
      )}

      {poolSummary && (
        <div className="vault-bento-strip">
          {poolSummary.usdCount > 0 && (
            <button
              type="button"
              className={`pool-stat-pill is-clickable ${vaultFilter === "balances" ? "is-active-filter" : ""}`}
              onClick={() =>
                setVaultFilter((f) => (f === "balances" ? "all" : "balances"))
              }
              title="Filter API USD balances"
            >
              <Wallet size={11} />
              <strong>${poolSummary.usdRemaining.toFixed(2)}</strong>
              <span>API cash</span>
            </button>
          )}
          {poolSummary.creditsCount > 0 && (
            <button
              type="button"
              className={`pool-stat-pill is-clickable ${vaultFilter === "credits" ? "is-active-filter" : ""}`}
              onClick={() =>
                setVaultFilter((f) => (f === "credits" ? "all" : "credits"))
              }
              title="Filter video & gen credits"
            >
              <Coins size={11} />
              <strong>
                {Math.round(poolSummary.creditsRemaining).toLocaleString()}
              </strong>
              <span>cr</span>
            </button>
          )}
          {poolSummary.usdSpentMonth > 0 && (
            <span
              className="pool-stat-pill"
              title="Logged API USD spend this calendar month"
            >
              <TrendingDown size={11} />
              <strong>${poolSummary.usdSpentMonth.toFixed(2)}</strong>
              <span>spent</span>
            </span>
          )}
          {poolSummary.expiringCount > 0 && (
            <button
              type="button"
              className={`pool-stat-pill is-amber is-clickable ${vaultFilter === "expiring" ? "is-active-filter" : ""}`}
              onClick={() =>
                setVaultFilter((f) => (f === "expiring" ? "all" : "expiring"))
              }
              title="Filter credits expiring within 7 days"
            >
              <BellRing size={11} />
              <strong>{poolSummary.expiringCount}</strong>
              <span>expiring</span>
            </button>
          )}
          {poolSummary.lowCount > 0 ? (
            <span className="pool-stat-pill is-warn">
              <AlertTriangle size={11} />
              <strong>{poolSummary.lowCount}</strong>
              <span>low</span>
            </span>
          ) : (
            <span className="pool-stat-pill is-ok">
              <span>Vault locked in</span>
            </span>
          )}
          {vaultFilter !== "all" && (
            <button
              type="button"
              className="filter-clear-btn"
              onClick={() => setVaultFilter("all")}
            >
              Show all
            </button>
          )}
        </div>
      )}

      {filteredServices.map((svc) => {
        const realIdx = services.findIndex((s) => s.id === svc.id);
        const activeValue =
          draftValues[svc.id] !== undefined
            ? draftValues[svc.id]
            : svc.currentValue;
        const isDraggingCard = draggingId === svc.id;
        const isDropTarget =
          dragOverId === svc.id && draggingId !== null && draggingId !== svc.id;
        return (
          <ManualServiceCard
            key={svc.id}
            svc={svc}
            cycleMuted={isCycleMuted(
              mutedResetCycles,
              `manual:${svc.id}`,
              svc.resetAt ?? svc.nextResetAt,
            )}
            onToggleMuteCycle={onToggleMuteCycle}
            index={realIdx}
            canReorder={vaultFilter === "all" && services.length > 1}
            activeValue={activeValue}
            compactView={compactView}
            pulseKey={pulseKeys[svc.id] ?? 0}
            highlighted={focusedServiceId === svc.id}
            nowMs={nowMs}
            syncing={syncingId === svc.id}
            isDragging={isDraggingCard}
            isDropTarget={isDropTarget}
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
        );
      })}

      {/* Rendered on the body so the header and footer can't cover it */}
      {drawerOpen && createPortal(
        <div className="drawer-backdrop" onClick={requestCloseDrawer}>
          <form
            className="drawer-sheet"
            onClick={(e) => e.stopPropagation()}
            onSubmit={handleSave}
          >
            <div className="drawer-header">
              <h3>{form.id ? "Edit AI Tool" : "Add AI Tool / Balance"}</h3>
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
                  placeholder="e.g. Google Flow, Higgsfield AI"
                  value={form.name}
                  onChange={(e) => setForm({ ...form, name: e.target.value })}
                />
              </label>

              <label className="field">
                <span>Plan / Pool Label</span>
                <input
                  type="text"
                  placeholder="e.g. Veo Credits, API Balance"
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
                          ? 50
                          : nextUnit === "credits"
                            ? 1000
                            : 500;
                    setForm({
                      ...form,
                      unit: nextUnit,
                      maxValue: defaultMax,
                      currentValue: 0,
                    });
                    setBalanceDraft("");
                  }}
                >
                  <option value="credits">Credits (cr)</option>
                  <option value="usd">USD Balance ($)</option>
                  <option value="requests">Requests (req)</option>
                  <option value="percent">Percentage (%)</option>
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
                    const capped = Math.min(form.currentValue, m);
                    setForm({ ...form, maxValue: m, currentValue: capped });
                    if (balanceDraft && capped !== form.currentValue) {
                      setBalanceDraft(String(capped));
                    }
                  }}
                />
              </label>

              <label className="field">
                <span>Reset Label</span>
                <input
                  type="text"
                  placeholder="e.g. Monthly, Prepaid"
                  value={form.resetLabel ?? ""}
                  onChange={(e) =>
                    setForm({ ...form, resetLabel: e.target.value })
                  }
                />
              </label>
            </div>

            {/* Unified Reset Schedule & Expiry Alerts */}
            <div className="reminder-box">
              <div className="reminder-box-head">
                <span className="reminder-box-title">
                  <CalendarClock size={12} />
                  <span>Reset Schedule &amp; Expiry Alerts</span>
                </span>
                <label className="reminder-check">
                  <input
                    type="checkbox"
                    checked={form.remindBeforeReset}
                    onChange={(e) =>
                      setForm({
                        ...form,
                        remindBeforeReset: e.target.checked,
                      })
                    }
                  />
                  <span>Alerts on</span>
                </label>
              </div>
              <div className="reminder-date-row">
                <input
                  type="datetime-local"
                  className="reminder-date-input"
                  value={isoToLocalDatetimeInput(form.resetAt ?? form.nextResetAt)}
                  onChange={(e) => {
                    const iso = localDatetimeInputToIso(e.target.value);
                    setForm({
                      ...form,
                      resetAt: iso,
                      nextResetAt: iso,
                      resetAnchorDay: null,
                      remindBeforeReset: iso ? true : form.remindBeforeReset,
                    });
                  }}
                />
                <div className="reminder-quick-pills">
                  <button
                    type="button"
                    className="drawer-preset-chip"
                    onClick={() => {
                      const iso = isoDateOffsetDays(7);
                      setForm({
                        ...form,
                        resetAt: iso,
                        nextResetAt: iso,
                        resetAnchorDay: null,
                        remindBeforeReset: true,
                      });
                    }}
                  >
                    +7d
                  </button>
                  <button
                    type="button"
                    className="drawer-preset-chip"
                    onClick={() => {
                      const iso = isoEndOfMonth();
                      setForm({
                        ...form,
                        resetAt: iso,
                        nextResetAt: iso,
                        resetAnchorDay: 31,
                        resetCadence: form.resetCadence ?? "monthly",
                        remindBeforeReset: true,
                      });
                    }}
                  >
                    Month End
                  </button>
                  <button
                    type="button"
                    className="drawer-preset-chip"
                    onClick={() => {
                      const iso = isoFirstOfNextMonth();
                      setForm({
                        ...form,
                        resetAt: iso,
                        nextResetAt: iso,
                        resetAnchorDay: 1,
                        resetCadence: form.resetCadence ?? "monthly",
                        remindBeforeReset: true,
                      });
                    }}
                  >
                    1st Next
                  </button>
                  {(form.resetAt || form.nextResetAt) && (
                    <button
                      type="button"
                      className="drawer-preset-chip"
                      onClick={() =>
                        setForm({
                          ...form,
                          resetAt: null,
                          nextResetAt: null,
                          autoResetEnabled: false,
                        })
                      }
                    >
                      Clear
                    </button>
                  )}
                </div>
              </div>

              {(form.resetAt || form.nextResetAt) && (
                <>
                  <div className="form-grid">
                    <label className="field">
                      <span>Repeat Cadence</span>
                      <select
                        value={form.resetCadence ?? ""}
                        onChange={(e) =>
                          setForm({
                            ...form,
                            resetCadence: (e.target.value ||
                              null) as ResetCadence | null,
                          })
                        }
                      >
                        <option value="">One-time / Manual</option>
                        <option value="daily">Daily</option>
                        <option value="weekly">Weekly</option>
                        <option value="monthly">Monthly</option>
                      </select>
                    </label>
                    <div className="field">
                      <span>Early Warning</span>
                      <div className="reminder-quick-pills">
                        {[
                          { hrs: 24, label: "24h" },
                          { hrs: 48, label: "48h" },
                          { hrs: 72, label: "3d" },
                        ].map((opt) => (
                          <button
                            key={opt.hrs}
                            type="button"
                            className={`preset-cat-pill ${form.reminderLeadHours === opt.hrs ? "is-active" : ""}`}
                            onClick={() =>
                              setForm({ ...form, reminderLeadHours: opt.hrs })
                            }
                          >
                            {opt.label}
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>
                  <div className="reminder-lead-row">
                    <label className="reminder-check">
                      <input
                        type="checkbox"
                        checked={Boolean(form.autoResetEnabled)}
                        onChange={(e) =>
                          setForm({
                            ...form,
                            autoResetEnabled: e.target.checked,
                          })
                        }
                      />
                      <span>Auto-refill on reset</span>
                    </label>
                    <label className="reminder-check" style={{ marginLeft: "auto" }}>
                      <input
                        type="checkbox"
                        checked={form.autoRenewPrompt}
                        onChange={(e) =>
                          setForm({ ...form, autoRenewPrompt: e.target.checked })
                        }
                      />
                      <span>Renew prompt</span>
                    </label>
                  </div>
                </>
              )}
            </div>

            <div className="field">
              <label className="field">
                <span>
                  {form.displayMode === "remaining"
                    ? "Current Balance"
                    : "Amount Used So Far"}{" "}
                  (type or slide)
                </span>
                <input
                  ref={balanceInputRef}
                  type="number"
                  required
                  min={0}
                  step="any"
                  placeholder={
                    form.apiProvider
                      ? "Your balance now (API sync will correct it)"
                      : "Enter what your account shows now"
                  }
                  value={balanceDraft}
                  onChange={(e) => {
                    setBalanceDraft(e.target.value);
                    const parsed = parseFloat(e.target.value);
                    const val = Number.isFinite(parsed) ? Math.max(0, parsed) : 0;
                    setForm({
                      ...form,
                      currentValue:
                        form.unit === "percent" ? Math.min(100, val) : val,
                      maxValue:
                        form.unit === "percent"
                          ? form.maxValue
                          : Math.max(form.maxValue, val),
                    });
                  }}
                />
              </label>
              <ArsenalSlidebar
                value={form.currentValue}
                max={Math.max(1, form.maxValue)}
                unit={form.unit}
                currency={editingService?.currency}
                displayMode={form.displayMode}
                accentColor={form.accentColor}
                alertThresholdPct={form.alertBelowPct}
                compact
                onChange={(v) => {
                  setForm({ ...form, currentValue: v });
                  setBalanceDraft(String(v));
                }}
              />
            </div>

            {/* Optional Live API Balance Sync */}
            <div className="drawer-subpanel">
              <div className="drawer-subpanel-head">
                <KeyRound size={12} />
                <span>Live API Balance Sync</span>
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
                  <option value="openrouter">OpenRouter Credits API</option>
                  <option value="deepseek">DeepSeek Balance API</option>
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
                          ? `API key stored in ${keyStoreName()} (enter to replace)`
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
                        title={`Remove API key from ${keyStoreName()}`}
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
                  securely in your {keyStoreName()}.
                </span>
              )}
            </div>

            <div className="picker-row">
              <div className="field">
                <span>Icon</span>
                <div className="icon-picker">
                  {ICON_OPTIONS.map(({ key, label, Icon }) => (
                    <button
                      key={key}
                      type="button"
                      className={`pick-btn ${form.iconKey === key ? "is-active" : ""}`}
                      onClick={() => setForm({ ...form, iconKey: key })}
                      title={label}
                      aria-label={label}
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
                <span>Stale Check-In Nudge</span>
                <select
                  value={form.staleCheckinDays ?? 0}
                  onChange={(e) => {
                    const v = parseInt(e.target.value, 10);
                    setForm({ ...form, staleCheckinDays: v > 0 ? v : null });
                  }}
                >
                  <option value={0}>Off</option>
                  <option value={3}>Every 3 days</option>
                  <option value={7}>Weekly (7 days)</option>
                  <option value={14}>Every 14 days</option>
                </select>
              </label>
            </div>

            <div className="form-grid">
              <label className="field">
                <span>Billing / Credits URL</span>
                <input
                  type="url"
                  placeholder="https://..."
                  value={form.dashboardUrl ?? ""}
                  onChange={(e) =>
                    setForm({ ...form, dashboardUrl: e.target.value })
                  }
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

            {form.id && editingSpentThisMonth > 0 && (
              <div className="reset-spend-row">
                <span>
                  Logged this month:{" "}
                  <strong>
                    {formatUnitValue(
                      editingSpentThisMonth,
                      form.unit,
                      editingService?.currency,
                    )}
                  </strong>
                </span>
                <label className="reminder-check">
                  <input
                    type="checkbox"
                    checked={Boolean(form.resetSpentThisMonth)}
                    onChange={(e) =>
                      setForm({
                        ...form,
                        resetSpentThisMonth: e.target.checked,
                      })
                    }
                  />
                  <span>Reset monthly spend on save</span>
                </label>
              </div>
            )}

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
                    : "Add to Vault"}
              </button>
            </div>
          </form>
        </div>,
        document.body,
      )}
    </div>
  );
};
