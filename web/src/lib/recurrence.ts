// Mirror of src/recurrence.rs so a phone can reschedule offline. Both are
// tested against recurrence.cases.json.
import type { Repeat } from "./gen/Repeat";
import { addDays, addMonths, daysInMonth, diffDays, parts, toDays, weekday } from "./dates";

export function nextDue(repeat: Repeat, due: string | null, doneOn: string): string {
  const every = Math.max(1, repeat.every);
  if (repeat.mode === "after_done") {
    if (repeat.unit === "day") return addDays(doneOn, every);
    if (repeat.unit === "week") return addDays(doneOn, every * 7);
    return addMonths(doneOn, every);
  }
  const base = due && due > doneOn ? due : doneOn;
  return firstOnOrAfter(repeat, addDays(base, 1));
}

export function firstDue(repeat: Repeat, start: string): string {
  return repeat.mode === "after_done" ? start : firstOnOrAfter(repeat, start);
}

function mondayOf(date: string): string {
  return addDays(date, -(weekday(date) - 1));
}

function monthIndex(date: string): number {
  const [y, m] = parts(date);
  return y * 12 + (m - 1);
}

export function firstOnOrAfter(repeat: Repeat, fromDate: string): string {
  const every = Math.max(1, repeat.every);
  const anchor = repeat.anchor;
  const from = fromDate < anchor ? anchor : fromDate;
  if (repeat.unit === "day") {
    const gap = diffDays(from, anchor);
    const steps = Math.ceil(gap / every);
    return addDays(anchor, steps * every);
  }
  if (repeat.unit === "week") {
    const days = repeat.weekdays.length ? repeat.weekdays : [weekday(anchor)];
    const anchorMonday = toDays(mondayOf(anchor));
    for (let offset = 0; offset < 7 * every + 7; offset++) {
      const day = addDays(from, offset);
      const week = (toDays(mondayOf(day)) - anchorMonday) / 7;
      if (week % every === 0 && days.includes(weekday(day))) return day;
    }
    return from;
  }
  const wanted = Math.min(31, Math.max(1, repeat.month_day ?? parts(anchor)[2]));
  const anchorIndex = monthIndex(anchor);
  const [fy, fm] = parts(from);
  const first = `${fy}-${String(fm).padStart(2, "0")}-01`;
  for (let m = 0; m <= 2 * every; m++) {
    const monthStart = addMonths(first, m);
    if ((monthIndex(monthStart) - anchorIndex) % every !== 0) continue;
    const [y, mo] = parts(monthStart);
    const day = Math.min(wanted, daysInMonth(y, mo));
    const candidate = `${y}-${String(mo).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
    if (candidate >= from) return candidate;
  }
  return from;
}

const UNIT_NAMES = { day: ["day", "days"], week: ["week", "weeks"], month: ["month", "months"] };

/** "every week", "every 2 weeks on Mon, Thu", "monthly on the 1st" */
export function describe(repeat: Repeat): string {
  const [one, many] = UNIT_NAMES[repeat.unit];
  let text = repeat.every === 1 ? `every ${one}` : `every ${repeat.every} ${many}`;
  if (repeat.mode === "fixed") {
    if (repeat.unit === "week" && repeat.weekdays.length) {
      const names = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
      text += ` on ${[...repeat.weekdays].sort().map((d) => names[d - 1]).join(", ")}`;
    } else if (repeat.unit === "month") {
      text += ` on day ${repeat.month_day ?? parts(repeat.anchor)[2]}`;
    }
  }
  return text;
}
