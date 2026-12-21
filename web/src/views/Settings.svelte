<script lang="ts">
  import { onMount } from "svelte";
  import Disclosure from "../components/Disclosure.svelte";
  import Icon from "../components/Icon.svelte";
  import { api, type DeviceInfo, type PairCode } from "../lib/api";
  import { ago } from "../lib/dates";
  import { between, hiddenSections, sectionOrder, sortedSections, sortedStores } from "../lib/queries";
  import { base64UrlToBytes, isIOS, isStandalone } from "../lib/platform";
  import { router } from "../lib/router.svelte";
  import { sync } from "../lib/sync.svelte";
  import { toast } from "../lib/toast.svelte";
  import { uuidv7 } from "../lib/uuid";

  let devices = $state<DeviceInfo[]>([]);
  let invite = $state<PairCode | null>(null);
  let inviteFor = $state<string | null>(null);
  let newMember = $state("");
  let addingDevice = $state(false);
  let digestTime = $state(sync.me?.digest_time ?? "08:00");
  let pushError = $state("");
  let busy = $state(false);
  let newSection = $state("");
  let newStore = $state("");
  let openStore = $state<string | null>(null);
  let confirm = $state<string | null>(null);
  let advanced = $state(false);

  const members = $derived(Object.values(sync.data.members).sort((a, b) => a.name.localeCompare(b.name)));
  const sections = $derived(sortedSections(sync.data));
  const stores = $derived(sortedStores(sync.data));
  const reminderOn = $derived(!!(sync.me?.digest_enabled && sync.me.has_push));
  const syncSummary = $derived(
    !sync.online ? (sync.pending ? `Offline · ${sync.pending} waiting` : "Offline") : sync.live ? "Live" : "Connecting…",
  );
  const openHidden = $derived(hiddenSections(sync.data, openStore));
  const openOrder = $derived(openStore ? sectionOrder(sync.data, openStore) : []);
  const usage = $derived.by(() => {
    const counts: Record<string, number> = {};
    for (const i of Object.values(sync.data.items)) if (i.section_id) counts[i.section_id] = (counts[i.section_id] ?? 0) + 1;
    return counts;
  });

  async function loadDevices() {
    try {
      devices = await api<DeviceInfo[]>("GET", "/api/devices");
    } catch {
      // offline
    }
  }
  onMount(loadDevices);

  function twoTap(key: string, run: () => void) {
    if (confirm === key) {
      confirm = null;
      run();
    } else {
      confirm = key;
    }
  }

  // Reminder
  async function enableReminder() {
    pushError = "";
    const vapid = sync.me?.vapid_public_key;
    if (!vapid) {
      pushError = "Reminders aren't set up on the server yet.";
      return;
    }
    if (!("serviceWorker" in navigator) || !("PushManager" in window)) {
      pushError =
        isIOS() && !isStandalone()
          ? "On iPhone, add Arki to your Home Screen first, then turn this on from there."
          : "This browser can't show notifications.";
      return;
    }
    busy = true;
    try {
      const permission = await Notification.requestPermission();
      if (permission !== "granted") {
        pushError = "Notifications are blocked. Allow them for Arki in the phone's settings.";
        return;
      }
      const reg = await navigator.serviceWorker.ready;
      const sub =
        (await reg.pushManager.getSubscription()) ??
        (await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: base64UrlToBytes(vapid) }));
      await api("POST", "/api/push/subscription", sub.toJSON());
      await saveReminder(true);
    } catch (e) {
      pushError = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  async function saveReminder(enabled: boolean) {
    await api("PUT", "/api/me/settings", { digest_enabled: enabled, digest_time: digestTime });
    await sync.refreshMe();
  }

  async function testReminder() {
    try {
      const res = await api<{ sent: number }>("POST", "/api/push/test");
      toast.show(res.sent ? "Sent" : "Not reaching this phone. Turn the reminder off and on.");
    } catch (e) {
      toast.show((e as Error).message);
    }
  }

  // Devices
  async function createInvite(memberId: string | null) {
    busy = true;
    try {
      invite = await api<PairCode>(
        "POST",
        "/api/pair-codes",
        memberId ? { member_id: memberId } : { new_member_name: newMember.trim() },
      );
      inviteFor = memberId ? (sync.data.members[memberId]?.name ?? "") : newMember.trim();
      sync.requestSync();
    } catch (e) {
      toast.show((e as Error).message);
    } finally {
      busy = false;
    }
  }

  async function shareInvite() {
    if (!invite) return;
    if (navigator.share) {
      await navigator.share({ title: "Join Arki", url: invite.url }).catch(() => undefined);
    } else {
      await navigator.clipboard.writeText(invite.url);
      toast.show("Link copied");
    }
  }

  async function revoke(d: DeviceInfo) {
    await api("DELETE", `/api/devices/${d.id}`);
    if (d.this_device) location.reload();
    else await loadDevices();
  }

  // Sections
  function moveSection(index: number, dir: -1 | 1) {
    const target = index + dir;
    if (target < 0 || target >= sections.length) return;
    const neighbours = dir === -1 ? [sections[target - 1], sections[target]] : [sections[target], sections[target + 1]];
    const s = sections[index];
    sync.mutate({ kind: "section.upsert", data: { id: s.id, name: s.name, pos: between(neighbours[0]?.pos, neighbours[1]?.pos) } });
  }

  function renameSection(id: string, name: string) {
    const s = sync.data.sections[id];
    if (s && name.trim() && name.trim() !== s.name) {
      sync.mutate({ kind: "section.upsert", data: { id, name: name.trim(), pos: s.pos } });
    }
  }

  function addSection(e: SubmitEvent) {
    e.preventDefault();
    if (!newSection.trim()) return;
    const last = sections[sections.length - 1];
    sync.mutate({ kind: "section.upsert", data: { id: uuidv7(), name: newSection.trim(), pos: between(last?.pos, undefined) } });
    newSection = "";
  }

  // Stores
  function moveInStore(storeId: string, index: number, dir: -1 | 1) {
    const store = sync.data.stores[storeId];
    const order = sectionOrder(sync.data, storeId).map((s) => s.id);
    const target = index + dir;
    if (!store || target < 0 || target >= order.length) return;
    [order[index], order[target]] = [order[target], order[index]];
    sync.mutate({ kind: "store.upsert", data: { ...store, section_order: order } });
  }

  function toggleInStore(storeId: string, sectionId: string) {
    const store = sync.data.stores[storeId];
    if (!store) return;
    const hidden = store.hidden_sections.includes(sectionId)
      ? store.hidden_sections.filter((id) => id !== sectionId)
      : [...store.hidden_sections, sectionId];
    sync.mutate({ kind: "store.upsert", data: { ...store, hidden_sections: hidden } });
  }

  function renameStore(id: string, name: string) {
    const s = sync.data.stores[id];
    if (s && name.trim() && name.trim() !== s.name) {
      sync.mutate({ kind: "store.upsert", data: { ...s, name: name.trim() } });
    }
  }

  function addStore(e: SubmitEvent) {
    e.preventDefault();
    if (!newStore.trim()) return;
    const last = stores[stores.length - 1];
    sync.mutate({
      kind: "store.upsert",
      data: { id: uuidv7(), name: newStore.trim(), pos: between(last?.pos, undefined), section_order: sections.map((s) => s.id), hidden_sections: [] },
    });
    newStore = "";
  }

  function renameMember(id: string, name: string) {
    const m = sync.data.members[id];
    if (m && name.trim() && name.trim() !== m.name) sync.mutate({ kind: "member.rename", data: { id, name: name.trim() } });
  }
</script>

<div class="page">
  <header class="page-header">
    <a class="icon-btn" href="#/{router.previous}" aria-label="Back"><Icon name="back" /></a>
    <h1>Settings</h1>
  </header>

  <div class="card">
    <Disclosure title="Shopping sections" summary={String(sections.length)}>
      {#each sections as s, i (s.id)}
        <div class="row compact">
          <input value={s.name} aria-label="Section name" maxlength="60" onchange={(e) => renameSection(s.id, e.currentTarget.value)} />
          <button class="icon-btn" aria-label="Move up" disabled={i === 0} onclick={() => moveSection(i, -1)}><Icon name="up" size={20} /></button>
          <button class="icon-btn" aria-label="Move down" disabled={i === sections.length - 1} onclick={() => moveSection(i, 1)}><Icon name="down" size={20} /></button>
          <button class="icon-btn" aria-label="Delete section"
            onclick={() => usage[s.id] ? toast.show(`${usage[s.id]} items use ${s.name}. Move them first.`) : twoTap(`sec-${s.id}`, () => sync.mutate({ kind: "section.delete", data: { id: s.id } }))}>
            {#if confirm === `sec-${s.id}`}<span class="sure">Sure?</span>{:else}<Icon name="x" size={20} />{/if}
          </button>
        </div>
      {/each}
      <form class="row" onsubmit={addSection}>
        <input bind:value={newSection} placeholder="New section" maxlength="60" />
        <button class="btn" disabled={!newSection.trim()}>Add</button>
      </form>
    </Disclosure>

    <Disclosure title="Stores" summary={stores.map((s) => s.name).join(", ")}>
      {#each stores as store (store.id)}
        <div class="row">
          <input value={store.name} aria-label="Store name" maxlength="40" onchange={(e) => renameStore(store.id, e.currentTarget.value)} />
          <button class="btn small" onclick={() => (openStore = openStore === store.id ? null : store.id)}>
            {openStore === store.id ? "Done" : "Order"}
          </button>
          <button class="icon-btn" aria-label="Delete store" onclick={() => twoTap(`store-${store.id}`, () => sync.mutate({ kind: "store.delete", data: { id: store.id } }))}>
            {#if confirm === `store-${store.id}`}<span class="sure">Sure?</span>{:else}<Icon name="x" size={20} />{/if}
          </button>
        </div>
        {#if openStore === store.id}
          <div class="order">
            {#each openOrder as s, i (s.id)}
              <div class={["row compact", openHidden.has(s.id) && "off"]}>
                <span class="row-main">{i + 1}. {s.name}</span>
                <button class="icon-btn" aria-label="{openHidden.has(s.id) ? 'Show' : 'Hide'} {s.name} at {store.name}"
                  onclick={() => toggleInStore(store.id, s.id)}><Icon name={openHidden.has(s.id) ? "eye-off" : "eye"} size={20} /></button>
                <button class="icon-btn" aria-label="Move up" disabled={i === 0} onclick={() => moveInStore(store.id, i, -1)}><Icon name="up" size={20} /></button>
                <button class="icon-btn" aria-label="Move down" disabled={i === openOrder.length - 1} onclick={() => moveInStore(store.id, i, 1)}><Icon name="down" size={20} /></button>
              </div>
            {/each}
          </div>
        {/if}
      {/each}
      <form class="row" onsubmit={addStore}>
        <input bind:value={newStore} placeholder="New store" maxlength="40" />
        <button class="btn" disabled={!newStore.trim()}>Add</button>
      </form>
    </Disclosure>

    <Disclosure title="Morning reminder" summary={reminderOn ? `On · ${sync.me?.digest_time}` : "Off"}>
      <div class="pad">
        {#if reminderOn && sync.me}
          <div class="inline">
            <input type="time" bind:value={digestTime} aria-label="Reminder time"
              onchange={() => digestTime && digestTime !== sync.me?.digest_time && saveReminder(true)} />
          </div>
          <div class="inline">
            <button class="btn" onclick={testReminder}>Send a test</button>
            <button class="btn" onclick={() => saveReminder(false)}>Turn off</button>
          </div>
        {:else}
          <div class="inline">
            <input type="time" bind:value={digestTime} aria-label="Reminder time" />
            <button class="btn primary" onclick={enableReminder} disabled={busy}>Turn on</button>
          </div>
        {/if}
        {#if pushError}<p class="error">{pushError}</p>{/if}
      </div>
    </Disclosure>
  </div>

  <button class="advanced-toggle" aria-expanded={advanced} onclick={() => (advanced = !advanced)}>
    Advanced <span class={["chev", advanced && "open"]}><Icon name="chevron" size={16} /></span>
  </button>

  {#if advanced}
    <div class="card">
      <Disclosure title="Devices" summary={String(devices.length)}>
        {#each devices as d (d.id)}
          <div class="row">
            <div class="row-main">
              <div class="row-title">{d.member_name} · {d.name || "Device"} {d.this_device ? "(this one)" : ""}</div>
              <div class="row-sub">Last used {ago(d.last_seen_at.slice(0, 10))}</div>
            </div>
            <button class="btn danger small" onclick={() => twoTap(`dev-${d.id}`, () => revoke(d))}>
              {confirm === `dev-${d.id}` ? "Sure?" : d.this_device ? "Sign out" : "Remove"}
            </button>
          </div>
        {/each}
        <div class="pad">
          {#if invite}
            <div class="invite">
              <p>For <strong>{inviteFor}</strong></p>
              <div class="qr">{@html invite.qr_svg}</div>
              <p class="code">{invite.code}</p>
              <p class="hint">Valid 30 minutes</p>
              <button class="btn primary block" onclick={shareInvite}>Share link</button>
              <button class="btn block done" onclick={() => { invite = null; addingDevice = false; loadDevices(); }}>Done</button>
            </div>
          {:else if addingDevice}
            <p>Whose device is it?</p>
            <div class="chips">
              {#each members as m (m.id)}
                <button class="chip" onclick={() => createInvite(m.id)} disabled={busy}>{m.name}</button>
              {/each}
            </div>
            <form class="inline new-member" onsubmit={(e) => { e.preventDefault(); if (newMember.trim()) createInvite(null); }}>
              <input bind:value={newMember} placeholder="Someone new" maxlength="40" />
              <button class="btn" disabled={!newMember.trim() || busy}>Add</button>
            </form>
          {:else}
            <button class="btn block" onclick={() => (addingDevice = true)}>Add a device</button>
          {/if}
        </div>
      </Disclosure>

      <Disclosure title="People" summary={members.map((m) => m.name).join(", ")}>
        {#each members as m (m.id)}
          <div class="row">
            <input value={m.name} aria-label="Name" maxlength="40" onchange={(e) => renameMember(m.id, e.currentTarget.value)} />
          </div>
        {/each}
      </Disclosure>

      <Disclosure title="Sync" summary={syncSummary} />
    </div>
  {/if}
</div>

<style>
  .pad {
    padding: 12px 16px;
  }
  .pad p {
    margin: 0 0 12px;
  }
  .inline {
    display: flex;
    gap: 8px;
    margin-bottom: 8px;
  }
  .inline input {
    flex: 1;
  }
  .row input {
    border: 0;
    background: none;
    padding: 8px 0;
  }
  .row.compact {
    min-height: 48px;
    padding: 2px 4px 2px 12px;
  }
  .small {
    min-height: 36px;
    padding: 6px 12px;
    font-size: 14px;
  }
  .icon-btn:disabled {
    opacity: 0.25;
  }
  .sure {
    font-size: 12px;
    color: var(--warn);
    font-weight: 700;
  }
  .off .row-main {
    color: var(--muted);
    text-decoration: line-through;
  }
  .order {
    background: var(--bg);
    border-bottom: 1px solid var(--line);
  }
  .invite {
    text-align: center;
  }
  .qr {
    display: inline-block;
    background: #fff;
    padding: 8px;
    border-radius: 12px;
    line-height: 0;
  }
  .code {
    font-family: ui-monospace, monospace;
    font-size: 30px;
    letter-spacing: 0.25em;
    margin: 12px 0 4px !important;
  }
  .done {
    margin-top: 8px;
  }
  .error {
    color: var(--warn);
    margin: 8px 0 0 !important;
  }
  .hint {
    margin: -2px 4px 8px;
  }
  .new-member {
    margin-top: 12px;
  }
  .advanced-toggle {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 28px 4px 8px;
    padding: 6px 0;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: 13px;
    font-weight: 650;
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  .chev {
    display: grid;
    transition: transform 0.15s;
  }
  .chev.open {
    transform: rotate(90deg);
  }
</style>
