import { describe, expect, it } from "vitest";
import type { ManualService } from "../types";
import { parseQuickLog } from "./quickLog";

const card = (over: Partial<ManualService>): ManualService =>
  ({
    id: over.name,
    unit: "credits",
    displayMode: "remaining",
    currentValue: 500,
    maxValue: 1000,
    ...over,
  }) as ManualService;

const services = [
  card({ name: "Google Flow" }),
  card({ name: "OpenAI API", unit: "usd", currentValue: 18.75, maxValue: 30 }),
  card({ name: "Cursor", displayMode: "used", currentValue: 80, maxValue: 500 }),
  card({ name: "Flow" }),
];
const run = (text: string) => {
  const log = parseQuickLog(text, services);
  return log && [log.service.name, log.nextValue, log.capped];
};

describe("parseQuickLog", () => {
  it("spends, tops up and sets a balance", () => {
    expect(run("google -100")).toEqual(["Google Flow", 400, false]);
    expect(run("Google Flow + 50")).toEqual(["Google Flow", 550, false]);
    expect(run("openai -$1.50")).toEqual(["OpenAI API", 17.25, false]);
    expect(run("openai=12.5")).toEqual(["OpenAI API", 12.5, false]);
  });

  it("raises the counter when a card tracks usage", () => {
    expect(run("cursor -20")).toEqual(["Cursor", 100, false]);
    expect(run("cursor +20")).toEqual(["Cursor", 60, false]);
  });

  it("prefers the closest name and reports a capped amount", () => {
    expect(run("flow -100")).toEqual(["Flow", 400, false]);
    expect(run("flow -9999")).toEqual(["Flow", 0, true]);
    expect(run("openai +100")).toEqual(["OpenAI API", 30, true]);
  });

  it("ignores ordinary searches", () => {
    for (const text of ["flow", "-100", "flow -", "nothing -5", "flow -1e3", ""]) {
      expect(run(text)).toBeNull();
    }
  });
});
