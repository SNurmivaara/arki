import { describe, expect, it } from "vitest";
import cases from "./recurrence.cases.json";
import type { Repeat } from "./gen/Repeat";
import { nextDue } from "./recurrence";
import { addMonths, friendly } from "./dates";

type Case = { name: string; repeat: Partial<Repeat> & Pick<Repeat, "every" | "unit" | "mode" | "anchor">; due: string | null; done_on: string; expected: string };

describe("nextDue matches the Rust implementation", () => {
  for (const c of cases as Case[]) {
    it(c.name, () => {
      const repeat: Repeat = { weekdays: [], month_day: null, ...c.repeat };
      expect(nextDue(repeat, c.due, c.done_on)).toBe(c.expected);
    });
  }
});

describe("dates", () => {
  it("clamps month arithmetic", () => {
    expect(addMonths("2026-01-31", 1)).toBe("2026-02-28");
    expect(addMonths("2026-12-15", 1)).toBe("2027-01-15");
  });
  it("labels dates relative to today", () => {
    expect(friendly("2026-12-21", "2026-12-21")).toBe("Today");
    expect(friendly("2026-12-24", "2026-12-21")).toBe("Thu");
    expect(friendly("2027-01-04", "2026-12-21")).toBe("Mon 4.1.");
  });
});
