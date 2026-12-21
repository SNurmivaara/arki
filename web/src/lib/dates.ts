// Dates are plain "YYYY-MM-DD" strings everywhere. Arithmetic goes through a
// day number so DST never shifts a date.

const DAY = 86_400_000;

export function toDays(date: string): number {
  const [y, m, d] = date.split("-").map(Number);
  return Math.round(Date.UTC(y, m - 1, d) / DAY);
}

export function fromDays(days: number): string {
  return new Date(days * DAY).toISOString().slice(0, 10);
}

export function today(): string {
  const now = new Date();
  return fromDays(Math.round(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) / DAY));
}

export function addDays(date: string, n: number): string {
  return fromDays(toDays(date) + n);
}

export function diffDays(a: string, b: string): number {
  return toDays(a) - toDays(b);
}

/** ISO weekday, 1 = Monday .. 7 = Sunday. */
export function weekday(date: string): number {
  return ((new Date(toDays(date) * DAY).getUTCDay() + 6) % 7) + 1;
}

export function parts(date: string): [number, number, number] {
  const [y, m, d] = date.split("-").map(Number);
  return [y, m, d];
}

export function daysInMonth(y: number, m: number): number {
  return new Date(Date.UTC(y, m, 0)).getUTCDate();
}

/** Adds months, clamping the day like chrono does (Jan 31 + 1 = Feb 28). */
export function addMonths(date: string, n: number): string {
  const [y, m, d] = parts(date);
  const index = y * 12 + (m - 1) + n;
  const ny = Math.floor(index / 12);
  const nm = (index % 12) + 1;
  const day = Math.min(d, daysInMonth(ny, nm));
  return `${ny}-${String(nm).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

export const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/** "Today", "Tomorrow", "Fri", "Mon 4.1." */
export function friendly(date: string, now = today()): string {
  const diff = diffDays(date, now);
  if (diff === 0) return "Today";
  if (diff === 1) return "Tomorrow";
  if (diff === -1) return "Yesterday";
  const [, m, d] = parts(date);
  const name = WEEKDAYS[weekday(date) - 1];
  if (diff > 1 && diff < 7) return name;
  return `${name} ${d}.${m}.`;
}

/** "3 d ago", "today" */
export function ago(date: string, now = today()): string {
  const diff = diffDays(now, date);
  if (diff <= 0) return "today";
  if (diff === 1) return "yesterday";
  if (diff < 14) return `${diff} d ago`;
  if (diff < 60) return `${Math.round(diff / 7)} wk ago`;
  return `${Math.round(diff / 30)} mo ago`;
}
