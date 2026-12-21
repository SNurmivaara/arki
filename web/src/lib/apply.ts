// Applies an op to local state optimistically. The server is authoritative:
// once an op is acknowledged, the server's rows replace whatever this guessed.
import type { Completion } from "./gen/Completion";
import type { Item } from "./gen/Item";
import type { Member } from "./gen/Member";
import type { Op } from "./gen/Op";
import type { Section } from "./gen/Section";
import type { Store } from "./gen/Store";
import type { Task } from "./gen/Task";
import { nextDue } from "./recurrence";

export type Tables = {
  members: Record<string, Member>;
  tasks: Record<string, Task>;
  completions: Record<string, Completion>;
  sections: Record<string, Section>;
  stores: Record<string, Store>;
  items: Record<string, Item>;
};

export const TABLES = ["members", "tasks", "completions", "sections", "stores", "items"] as const;

export function emptyTables(): Tables {
  return { members: {}, tasks: {}, completions: {}, sections: {}, stores: {}, items: {} };
}

export function normalizeName(name: string): string {
  return name.trim().split(/\s+/).join(" ").toLowerCase();
}

export function findItemByName(t: Tables, name: string): Item | undefined {
  const norm = normalizeName(name);
  return Object.values(t.items).find((i) => normalizeName(i.name) === norm);
}

export function applyOp(t: Tables, op: Op, memberId: string | null): void {
  const now = op.client_ts;
  switch (op.kind) {
    case "task.upsert": {
      const d = op.data;
      const prev = t.tasks[d.id];
      t.tasks[d.id] = {
        id: d.id,
        title: d.title.trim(),
        note: d.note.trim(),
        repeat: d.repeat,
        due_date: d.due_date,
        done_at: prev?.done_at ?? null,
        created_at: prev?.created_at ?? now,
        deleted: false,
        seq: 0,
      };
      return;
    }
    case "task.delete":
      delete t.tasks[op.data.id];
      return;
    case "task.complete": {
      const d = op.data;
      const task = t.tasks[d.id];
      if (!task) return;
      let next: string | null = null;
      if (task.repeat) {
        if (task.due_date !== d.due) return;
        next = nextDue(task.repeat, d.due, d.done_on);
        task.due_date = next;
      } else {
        if (task.done_at) return;
        task.done_at = now;
      }
      t.completions[d.completion_id] = {
        id: d.completion_id,
        task_id: d.id,
        member_id: memberId,
        done_on: d.done_on,
        done_at: now,
        prev_due: d.due,
        next_due: next,
        deleted: false,
        seq: 0,
      };
      return;
    }
    case "task.uncomplete": {
      const c = t.completions[op.data.completion_id];
      if (!c) return;
      const task = t.tasks[c.task_id];
      if (task?.repeat) {
        if (task.due_date === c.next_due) task.due_date = c.prev_due;
      } else if (task) {
        task.done_at = null;
      }
      delete t.completions[c.id];
      return;
    }
    case "item.upsert": {
      const d = op.data;
      const existing = t.items[d.id];
      if (existing) {
        existing.name = d.name.trim();
        existing.section_id = d.section_id;
        if (d.state && d.state !== existing.state) {
          existing.state = d.state;
          existing.state_changed_at = now;
          existing.bought_at = null;
        }
        return;
      }
      const same = findItemByName(t, d.name);
      if (same) {
        if (d.state) same.state = d.state;
        return;
      }
      t.items[d.id] = {
        id: d.id,
        name: d.name.trim(),
        section_id: d.section_id,
        state: d.state ?? "need",
        note: "",
        state_changed_at: now,
        bought_at: null,
        pantry: false,
        merged_into: null,
        deleted: false,
        seq: 0,
      };
      return;
    }
    case "item.set_state": {
      const item = t.items[op.data.id];
      if (!item) return;
      item.state = op.data.state;
      item.state_changed_at = now;
      item.bought_at = op.data.shopping && op.data.state === "have" ? now : null;
      if (op.data.state === "have") item.note = "";
      return;
    }
    case "item.set_pantry": {
      const item = t.items[op.data.id];
      if (item) item.pantry = op.data.pantry;
      return;
    }
    case "cart.clear":
      for (const item of Object.values(t.items)) item.bought_at = null;
      return;
    case "item.set_note": {
      const item = t.items[op.data.id];
      if (item) item.note = op.data.note.trim();
      return;
    }
    case "item.delete":
      delete t.items[op.data.id];
      return;
    case "section.upsert": {
      const d = op.data;
      t.sections[d.id] = { id: d.id, name: d.name.trim(), pos: d.pos, deleted: false, seq: 0 };
      return;
    }
    case "section.delete":
      for (const item of Object.values(t.items)) {
        if (item.section_id === op.data.id) item.section_id = null;
      }
      delete t.sections[op.data.id];
      return;
    case "store.upsert": {
      const d = op.data;
      t.stores[d.id] = { ...d, name: d.name.trim(), hidden_sections: d.hidden_sections ?? [], deleted: false, seq: 0 };
      return;
    }
    case "store.delete":
      delete t.stores[op.data.id];
      return;
    case "member.rename": {
      const m = t.members[op.data.id];
      if (m) m.name = op.data.name.trim();
      return;
    }
  }
}
