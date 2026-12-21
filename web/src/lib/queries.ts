// Derived views over the synced tables.
import type { Tables } from "./apply";
import type { Item } from "./gen/Item";
import type { Section } from "./gen/Section";
import type { Store } from "./gen/Store";
import type { Task } from "./gen/Task";
import { addDays } from "./dates";

export function sortedSections(t: Tables): Section[] {
  return Object.values(t.sections).sort((a, b) => a.pos - b.pos);
}

export function sortedStores(t: Tables): Store[] {
  return Object.values(t.stores).sort((a, b) => a.pos - b.pos || a.name.localeCompare(b.name));
}

/** Section order for a store: its own order first, then anything it hasn't placed yet. */
export function sectionOrder(t: Tables, storeId: string | null): Section[] {
  const all = sortedSections(t);
  const store = storeId ? t.stores[storeId] : undefined;
  if (!store) return all;
  const byId = new Map(all.map((s) => [s.id, s]));
  const ordered = store.section_order.map((id) => byId.get(id)).filter((s): s is Section => !!s);
  const placed = new Set(ordered.map((s) => s.id));
  return [...ordered, ...all.filter((s) => !placed.has(s.id))];
}

/** Sections the store doesn't carry. "All" hides nothing. */
export function hiddenSections(t: Tables, storeId: string | null): Set<string> {
  return new Set((storeId && t.stores[storeId]?.hidden_sections) || []);
}

export type Group<T> = { id: string; name: string; items: T[] };

/**
 * Items grouped by section in the store's order. Unsorted (no section) comes
 * first so new items get noticed. `includeEmpty` shows every section, for use
 * as drop zones while dragging.
 */
export function groupItems(t: Tables, items: Item[], storeId: string | null, includeEmpty = false): Group<Item>[] {
  const unsorted: Group<Item> = { id: "", name: "Unsorted", items: [] };
  const hidden = hiddenSections(t, storeId);
  const groups: Group<Item>[] = sectionOrder(t, storeId)
    .filter((s) => !hidden.has(s.id))
    .map((s) => ({ id: s.id, name: s.name, items: [] }));
  const index = new Map(groups.map((g) => [g.id, g]));
  for (const item of items) {
    (index.get(item.section_id ?? "") ?? unsorted).items.push(item);
  }
  const all = [unsorted, ...groups].filter((g) => g.items.length > 0 || (includeEmpty && g.id !== ""));
  for (const g of all) g.items.sort((a, b) => a.name.localeCompare(b.name, "fi"));
  return all;
}

export type TaskGroups = {
  overdue: Task[];
  today: Task[];
  week: Task[];
  later: Task[];
  someday: Task[];
  done: Task[];
};

export function groupTasks(t: Tables, now: string): TaskGroups {
  const groups: TaskGroups = { overdue: [], today: [], week: [], later: [], someday: [], done: [] };
  const weekEnd = addDays(now, 6);
  const doneSince = addDays(now, -7);
  for (const task of Object.values(t.tasks)) {
    if (task.done_at) {
      if (task.done_at.slice(0, 10) >= doneSince) groups.done.push(task);
    } else if (!task.due_date) groups.someday.push(task);
    else if (task.due_date < now) groups.overdue.push(task);
    else if (task.due_date === now) groups.today.push(task);
    else if (task.due_date <= weekEnd) groups.week.push(task);
    else groups.later.push(task);
  }
  const byDue = (a: Task, b: Task) =>
    (a.due_date ?? "").localeCompare(b.due_date ?? "") || a.title.localeCompare(b.title);
  for (const key of ["overdue", "today", "week", "later"] as const) groups[key].sort(byDue);
  groups.someday.sort((a, b) => a.created_at.localeCompare(b.created_at));
  groups.done.sort((a, b) => (b.done_at ?? "").localeCompare(a.done_at ?? ""));
  return groups;
}

export function lastCompletion(t: Tables, taskId: string) {
  let latest = null;
  for (const c of Object.values(t.completions)) {
    if (c.task_id === taskId && (!latest || c.done_at > latest.done_at)) latest = c;
  }
  return latest;
}

export function completionsFor(t: Tables, taskId: string, limit = 5) {
  return Object.values(t.completions)
    .filter((c) => c.task_id === taskId)
    .sort((a, b) => b.done_at.localeCompare(a.done_at))
    .slice(0, limit);
}

export function memberName(t: Tables, id: string | null): string {
  return (id && t.members[id]?.name) || "someone";
}

/** Position between neighbours, so a reorder touches one row. */
export function between(before: number | undefined, after: number | undefined): number {
  if (before === undefined && after === undefined) return 1;
  if (before === undefined) return (after as number) - 1;
  if (after === undefined) return before + 1;
  return (before + after) / 2;
}
