import React, { useState } from "react";
import type { BackupPreview } from "../types";
import { formatDateTime } from "../utils/format";

/** "resetReminderMinRemainingPct" -> "reset reminder min remaining pct" */
function readableKey(key: string): string {
  return key.replace(/([A-Z])/g, " $1").toLowerCase();
}

export const BackupPreviewCard: React.FC<{
  preview: BackupPreview;
  onConfirm: () => Promise<void>;
  onCancel: () => void;
}> = ({ preview, onConfirm, onCancel }) => {
  const [busy, setBusy] = useState(false);
  const exported = preview.exportedAt ? new Date(preview.exportedAt) : null;
  const rows: Array<[string, string[], boolean?]> = [
    ["Cards added", preview.added],
    ["Cards changed", preview.changed],
    ["Cards removed", preview.removed, true],
    ["Settings changed", preview.changedSettings.map(readableKey)],
  ];
  const visibleRows = rows.filter(([, items]) => items.length > 0);

  return (
    <div className="import-preview" role="region" aria-label="Import preview">
      <strong>
        {exported && !Number.isNaN(exported.getTime())
          ? `Backup from ${formatDateTime(exported, { dateStyle: "medium", timeStyle: "short" })}`
          : "Backup with no date"}
      </strong>
      {visibleRows.length === 0 ? (
        <p>This backup matches what you have now.</p>
      ) : (
        <ul>
          {visibleRows.map(([label, items, danger]) => (
            <li key={label} className={danger ? "is-danger" : ""}>
              <span>
                {label} ({items.length})
              </span>
              {items.join(", ")}
            </li>
          ))}
        </ul>
      )}
      <div className="import-preview-actions">
        <button
          type="button"
          className="secondary-btn"
          onClick={onCancel}
          disabled={busy}
        >
          Cancel
        </button>
        <button
          type="button"
          className="primary-pill-btn"
          disabled={busy || visibleRows.length === 0}
          onClick={async () => {
            setBusy(true);
            await onConfirm();
            setBusy(false);
          }}
        >
          {busy ? "Importing..." : "Import"}
        </button>
      </div>
    </div>
  );
};
