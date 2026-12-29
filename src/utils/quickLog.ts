import type { ManualService } from "../types";

export interface QuickLog {
  service: ManualService;
  /** New stored value, in the card's own track mode. */
  nextValue: number;
  /** The change was cut off at zero or at the card's maximum. */
  capped: boolean;
}

/**
 * Reads commands like `flow -100` (spent), `deepseek +20` (topped up) and `openai =12.5`
 * (set what the card shows). Returns null when the text isn't one or no card matches.
 */
export function parseQuickLog(
  text: string,
  services: ManualService[],
): QuickLog | null {
  const match = /^(.*\S)\s*([+\-−=])\s*[$¥]?\s*(\d+(?:\.\d+)?|\.\d+)$/.exec(
    text.trim(),
  );
  if (!match) return null;
  const amount = Number(match[3]);
  const service = findService(match[1].toLowerCase(), services);
  if (!service || !Number.isFinite(amount)) return null;

  let target: number;
  if (match[2] === "=") {
    target = amount;
  } else {
    // Spending lowers a balance but raises a "used" counter
    const spends = match[2] !== "+";
    const raises = spends === (service.displayMode === "used");
    target = service.currentValue + (raises ? amount : -amount);
  }
  const nextValue =
    Math.round(Math.max(0, Math.min(service.maxValue, target)) * 100) / 100;
  return {
    service,
    nextValue,
    capped: Math.abs(nextValue - target) > 0.005,
  };
}

/** Best match first: exact name, start of the name, start of a word, anywhere. */
function findService(
  query: string,
  services: ManualService[],
): ManualService | null {
  const rank = (service: ManualService): number => {
    const name = service.name.toLowerCase();
    if (name === query) return 0;
    if (name.startsWith(query)) return 1;
    if (name.split(/\s+/).some((word) => word.startsWith(query))) return 2;
    return name.includes(query) ? 3 : Infinity;
  };
  let best: ManualService | null = null;
  for (const service of services) {
    if (rank(service) < (best ? rank(best) : Infinity)) best = service;
  }
  return best;
}
