// Local-first sync engine.
//
// - `server` holds the rows as the server last sent them; `outbox` holds ops
//   not yet acknowledged. Both persist in IndexedDB.
// - What the UI shows (`data`) is always server + outbox replayed on top, so an
//   acknowledged op simply moves from the outbox into the server rows.
// - The SSE stream only pokes; every change arrives through a cursor pull.
import { del, get, set } from "idb-keyval";
import { api, ApiError, type Me } from "./api";
import { applyOp, emptyTables, TABLES, type Tables } from "./apply";
import type { Op } from "./gen/Op";
import type { OpKind } from "./gen/OpKind";
import type { OpsResponse } from "./gen/OpsResponse";
import type { SyncResponse } from "./gen/SyncResponse";
import { toast } from "./toast.svelte";
import { uuidv7 } from "./uuid";

const STATE_KEY = "arki-state-v1";
const ME_KEY = "arki-me-v1";
const BATCH = 100;

type Persisted = { server: Tables; cursor: number; outbox: Op[] };

export type Status = "loading" | "unpaired" | "ready";

class Sync {
  status = $state<Status>("loading");
  data = $state<Tables>(emptyTables());
  me = $state<Me | null>(null);
  online = $state(typeof navigator === "undefined" ? true : navigator.onLine);
  live = $state(false);
  pending = $state(0);

  private server: Tables = emptyTables();
  private outbox: Op[] = [];
  private cursor = 0;
  private running: Promise<void> | null = null;
  private again = false;
  private events: EventSource | null = null;
  private started = false;

  async start(): Promise<void> {
    const saved = await get<Persisted>(STATE_KEY);
    if (saved) {
      this.server = saved.server;
      this.cursor = saved.cursor;
      this.outbox = saved.outbox;
    }
    this.me = (await get<Me>(ME_KEY)) ?? null;
    this.recompute();

    try {
      this.me = await api<Me>("GET", "/api/me");
      await set(ME_KEY, $state.snapshot(this.me));
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) {
        await this.forget();
        this.status = "unpaired";
        return;
      }
      // Offline: carry on with what's stored, if anything.
      if (!this.me) {
        this.status = "unpaired";
        return;
      }
    }
    this.status = "ready";
    this.wire();
    this.requestSync();
  }

  async refreshMe(): Promise<void> {
    this.me = await api<Me>("GET", "/api/me");
    await set(ME_KEY, $state.snapshot(this.me));
  }

  /** Records an op locally and sends it when possible. */
  mutate(kind: OpKind): Op {
    const op = { op_id: uuidv7(), client_ts: new Date().toISOString(), ...kind } as Op;
    this.outbox.push(op);
    this.recompute();
    void this.persist();
    this.requestSync();
    return op;
  }

  requestSync(): void {
    if (this.status !== "ready") return;
    if (this.running) {
      this.again = true;
      return;
    }
    this.running = this.loop().finally(() => {
      this.running = null;
    });
  }

  private async loop(): Promise<void> {
    try {
      do {
        this.again = false;
        if (this.outbox.length) {
          await this.pushOps();
        } else {
          await this.pull();
        }
      } while (this.again || this.outbox.length > 0);
      this.online = true;
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) {
        await this.forget();
        this.status = "unpaired";
        return;
      }
      if (e instanceof ApiError && e.status < 500) {
        toast.show(e.message);
      } else {
        // Network trouble: the outbox waits for the next online/visibility/timer nudge.
        this.online = false;
      }
    }
  }

  private async pushOps(): Promise<void> {
    const batch = this.outbox.slice(0, BATCH);
    const res = await api<OpsResponse>("POST", "/api/ops", { since: this.cursor, ops: batch });
    const handled = new Set(res.results.map((r) => r.op_id));
    for (const r of res.results) {
      if (!r.ok && r.error) toast.show(r.error);
    }
    this.merge(res.sync);
    this.outbox = this.outbox.filter((op) => !handled.has(op.op_id));
    this.recompute();
    await this.persist();
  }

  private async pull(): Promise<void> {
    const res = await api<SyncResponse>("GET", `/api/sync?since=${this.cursor}`);
    const changed =
      res.full || TABLES.some((t) => res.changes[t].length > 0) || res.cursor !== this.cursor;
    if (!changed) return;
    this.merge(res);
    this.recompute();
    await this.persist();
  }

  private merge(res: SyncResponse): void {
    if (res.full) this.server = emptyTables();
    for (const table of TABLES) {
      const target = this.server[table] as Record<string, { id: string; deleted?: boolean }>;
      for (const row of res.changes[table] as { id: string; deleted?: boolean }[]) {
        if (row.deleted) delete target[row.id];
        else target[row.id] = row;
      }
    }
    this.cursor = res.cursor;
  }

  private recompute(): void {
    const view = structuredClone(this.server);
    const member = this.me?.member_id ?? null;
    for (const op of this.outbox) applyOp(view, op, member);
    this.data = view;
    this.pending = this.outbox.length;
  }

  private async persist(): Promise<void> {
    await set(STATE_KEY, { server: this.server, cursor: this.cursor, outbox: this.outbox });
  }

  async forget(): Promise<void> {
    this.disconnect();
    this.server = emptyTables();
    this.outbox = [];
    this.cursor = 0;
    this.me = null;
    this.recompute();
    await del(STATE_KEY);
    await del(ME_KEY);
  }

  private wire(): void {
    if (this.started) return;
    this.started = true;
    this.connect();
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) {
        // iOS kills background connections anyway; close cleanly and catch up on return.
        this.disconnect();
      } else {
        this.connect();
        this.requestSync();
      }
    });
    window.addEventListener("online", () => {
      this.online = true;
      this.connect();
      this.requestSync();
    });
    window.addEventListener("offline", () => {
      this.online = false;
    });
    setInterval(() => {
      if (this.outbox.length || !this.live) this.requestSync();
    }, 20_000);
  }

  private connect(): void {
    if (this.events || document.hidden || this.status !== "ready") return;
    const es = new EventSource("/api/events");
    es.addEventListener("hello", () => {
      this.live = true;
      this.online = true;
      this.requestSync();
    });
    es.addEventListener("poke", (e) => {
      if (Number((e as MessageEvent).data) !== this.cursor) this.requestSync();
    });
    es.onerror = () => {
      this.live = false;
    };
    this.events = es;
  }

  private disconnect(): void {
    this.events?.close();
    this.events = null;
    this.live = false;
  }
}

export const sync = new Sync();

export function deviceName(): string {
  const ua = navigator.userAgent;
  if (/iPhone/.test(ua)) return "iPhone";
  if (/iPad/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) return "iPad";
  if (/Android/.test(ua)) return /Mobile/.test(ua) ? "Android phone" : "Android tablet";
  if (/Macintosh/.test(ua)) return "Mac";
  if (/Windows/.test(ua)) return "Windows";
  if (/Linux/.test(ua)) return "Linux";
  return "Browser";
}

export async function redeemPairCode(code: string): Promise<void> {
  await api("POST", "/api/pair", { code, device_name: deviceName() });
  await sync.start();
}
