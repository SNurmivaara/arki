<script lang="ts">
  import Check from "../components/Check.svelte";
  import Icon from "../components/Icon.svelte";
  import SyncDot from "../components/SyncDot.svelte";
  import { findItemByName, normalizeName } from "../lib/apply";
  import { dragToSection } from "../lib/dragsort";
  import type { Item } from "../lib/gen/Item";
  import { groupItems, hiddenSections, sortedStores } from "../lib/queries";
  import { sync } from "../lib/sync.svelte";
  import { toast } from "../lib/toast.svelte";
  import { uuidv7 } from "../lib/uuid";
  import ItemSheet from "./ItemSheet.svelte";

  const STORE_KEY = "arki-store";
  let chosenStore = $state<string | null>(localStorage.getItem(STORE_KEY) || null);
  let query = $state("");
  let dragging = $state(false);
  let editing = $state<Item | null>(null);
  let input: HTMLInputElement | undefined = $state();

  const stores = $derived(sortedStores(sync.data));
  // Falls back to all stores if the remembered one was deleted.
  const storeId = $derived(chosenStore && sync.data.stores[chosenStore] ? chosenStore : null);
  const items = $derived(Object.values(sync.data.items));
  const hidden = $derived(hiddenSections(sync.data, storeId));
  const needed = $derived(items.filter((i) => i.state === "need"));
  const groups = $derived(groupItems(sync.data, needed.filter((i) => !hidden.has(i.section_id ?? "")), storeId, dragging));
  // Things on the list that the picked store doesn't sell, kept out of the way but not lost.
  const elsewhere = $derived(
    needed
      .filter((i) => hidden.has(i.section_id ?? ""))
      .sort((a, b) => sectionName(a.section_id).localeCompare(sectionName(b.section_id)) || a.name.localeCompare(b.name, "fi")),
  );
  const storeName = $derived((storeId && sync.data.stores[storeId]?.name) || "");
  let showElsewhere = $state(false);
  // The cart is shared by every phone: everything ticked off on this screen in
  // the last few hours. A trip ends on its own, or with "Done shopping".
  const CART_HOURS = 3;
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 60_000);
    return () => clearInterval(timer);
  });
  const inCart = $derived(
    items
      .filter((i) => i.state === "have" && i.bought_at && now - Date.parse(i.bought_at) < CART_HOURS * 3_600_000)
      .sort((a, b) => (b.bought_at ?? "").localeCompare(a.bought_at ?? "")),
  );
  const suggestions = $derived.by(() => {
    const q = normalizeName(query);
    if (!q) return [];
    return items
      .filter((i) => normalizeName(i.name).includes(q))
      .sort(
        (a, b) =>
          Number(!normalizeName(b.name).startsWith(q)) - Number(!normalizeName(a.name).startsWith(q)) ||
          Number(a.state === "need") - Number(b.state === "need") ||
          a.name.localeCompare(b.name, "fi"),
      )
      .slice(0, 6);
  });

  function chooseStore(id: string) {
    chosenStore = id || null;
    localStorage.setItem(STORE_KEY, id);
  }

  function sectionName(id: string | null) {
    return (id && sync.data.sections[id]?.name) || "Unsorted";
  }

  function pick(item: Item) {
    query = "";
    if (item.state === "need") {
      toast.show(`${item.name} is already on the list`);
    } else {
      sync.mutate({ kind: "item.set_state", data: { id: item.id, state: "need", shopping: false } });
    }
    input?.focus();
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    const name = query.trim();
    if (!name) return;
    const existing = findItemByName(sync.data, name);
    if (existing) {
      // Known items keep the section they were last in.
      pick(existing);
      return;
    }
    sync.mutate({ kind: "item.upsert", data: { id: uuidv7(), name, section_id: null, state: "need" } });
    query = "";
    input?.focus();
  }

  function moveTo(itemId: string, sectionId: string | null) {
    const item = sync.data.items[itemId];
    if (!item || item.section_id === sectionId) return;
    sync.mutate({ kind: "item.upsert", data: { id: item.id, name: item.name, section_id: sectionId, state: null } });
  }

  function check(item: Item) {
    sync.mutate({ kind: "item.set_state", data: { id: item.id, state: "have", shopping: true } });
  }

  function uncheck(item: Item) {
    sync.mutate({ kind: "item.set_state", data: { id: item.id, state: "need", shopping: false } });
  }

  function doneShopping() {
    sync.mutate({ kind: "cart.clear", data: {} });
    toast.show("Done shopping");
  }
</script>

<div class="page">
  <header class="page-header">
    <h1>Shopping</h1>
    <SyncDot />
    <a class="icon-btn" href="#/settings" aria-label="Settings"><Icon name="settings" /></a>
  </header>

  {#if stores.length}
    <label class={["store-pill", storeId && "on"]}>
      <select aria-label="Store" value={storeId ?? ""} onchange={(e) => chooseStore(e.currentTarget.value)}>
        <option value="">All stores</option>
        {#each stores as s (s.id)}
          <option value={s.id}>{s.name}</option>
        {/each}
      </select>
      <span class="pill-chevron"><Icon name="chevron" size={16} /></span>
    </label>
  {/if}

  {#if groups.length === 0 && elsewhere.length === 0 && inCart.length === 0}
    <div class="empty">
      <p>The list is empty.</p>
    </div>
  {/if}

  <div {@attach dragToSection({ ondrop: moveTo, ondragchange: (d) => (dragging = d) })}>
    {#each groups as group (group.id)}
      <section data-drop-section={group.id}>
        <h2 class="group-title">{group.name}</h2>
        {#if group.items.length}
          <div class="card">
            {#each group.items as item (item.id)}
              <div class="row" data-drag-id={item.id}>
                <Check label="Got {item.name}" onclick={() => check(item)} />
                <button class="row-main plain" onclick={() => (editing = item)}>
                  <div class="row-title">{item.name}</div>
                  {#if item.note}<div class="row-sub">{item.note}</div>{/if}
                </button>
              </div>
            {/each}
          </div>
        {:else}
          <div class="drop-zone">Drop here</div>
        {/if}
      </section>
    {/each}
  </div>

  {#if elsewhere.length}
    <button class="group-title elsewhere-toggle" aria-expanded={showElsewhere} onclick={() => (showElsewhere = !showElsewhere)}>
      Not at {storeName} ({elsewhere.length})
      <span class={["chev", showElsewhere && "open"]}><Icon name="chevron" size={16} /></span>
    </button>
    {#if showElsewhere}
      <div class="card elsewhere">
        {#each elsewhere as item (item.id)}
          <div class="row">
            <Check label="Got {item.name}" onclick={() => check(item)} />
            <button class="row-main plain" onclick={() => (editing = item)}>
              <div class="row-title">{item.name}</div>
              <div class="row-sub">{sectionName(item.section_id)}{item.note ? ` · ${item.note}` : ""}</div>
            </button>
          </div>
        {/each}
      </div>
    {/if}
  {/if}

  {#if inCart.length}
    <h2 class="group-title">
      In cart ({inCart.length})
      <button class="clear" onclick={doneShopping}>Done shopping</button>
    </h2>
    <div class="card cart">
      {#each inCart as item (item.id)}
        <div class="row">
          <Check checked label="Put {item.name} back on the list" onclick={() => uncheck(item)} />
          <div class="row-main"><div class="row-title">{item.name}</div></div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<form class="addbar" onsubmit={submit}>
  {#if suggestions.length}
    <div class="panel suggestions">
      {#each suggestions as s (s.id)}
        <button type="button" class="suggestion" onclick={() => pick(s)}>
          <span class="name">{s.name}</span>
          <span class="meta">{sectionName(s.section_id)}{s.state === "need" ? " · on the list" : s.pantry ? " · in the pantry" : ""}</span>
        </button>
      {/each}
    </div>
  {/if}
  <div class="bar">
    <input bind:this={input} bind:value={query} placeholder="Add to list…"
      enterkeyhint="done" autocomplete="off" autocapitalize="sentences" aria-label="Add item" />
    <button class="add" type="submit" aria-label="Add" disabled={!query.trim()}><Icon name="plus" /></button>
  </div>
</form>

{#if editing}
  <ItemSheet item={editing} onclose={() => (editing = null)} />
{/if}

<style>
  .plain {
    border: 0;
    background: none;
    padding: 6px 0;
    text-align: left;
  }
  .store-pill {
    position: relative;
    display: inline-flex;
    align-items: center;
    max-width: 100%;
    margin-bottom: 4px;
    border-radius: 999px;
    background: var(--chip);
    color: var(--ink);
  }
  .store-pill.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .store-pill select {
    appearance: none;
    -webkit-appearance: none;
    min-height: 40px;
    max-width: 100%;
    padding: 8px 38px 8px 16px;
    border: 0;
    border-radius: 999px;
    background: none;
    color: inherit;
    font: inherit;
    font-size: 17px;
    font-weight: 600;
    text-overflow: ellipsis;
    field-sizing: content;
  }
  /* The open list is drawn by the browser; don't let it inherit the pill's colours. */
  .store-pill option {
    color: var(--ink);
    background: var(--surface);
    font-weight: 400;
  }
  .pill-chevron {
    position: absolute;
    right: 14px;
    display: grid;
    pointer-events: none;
    transform: rotate(90deg);
  }
  .elsewhere-toggle {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    border: 0;
    background: none;
    text-align: left;
  }
  .chev {
    display: grid;
    transition: transform 0.15s;
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .clear {
    margin-left: auto;
    border: 0;
    background: none;
    color: var(--accent);
    font-weight: 600;
    text-transform: none;
    letter-spacing: 0;
    font-size: 14px;
  }
  .cart .row-title {
    text-decoration: line-through;
    color: var(--muted);
  }
  .addbar {
    position: fixed;
    left: 0;
    right: 0;
    bottom: calc(var(--tabbar) + var(--safe-bottom));
    z-index: 15;
    max-width: 640px;
    margin: 0 auto;
    padding: 0 12px 10px;
  }
  :global(html.dragging) .addbar {
    display: none;
  }
  :global(html.kb-open) .addbar {
    bottom: var(--kb);
  }
  .bar {
    display: flex;
    gap: 8px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 16px;
    padding: 6px;
    box-shadow: var(--shadow);
  }
  .bar input {
    border: 0;
    background: none;
    padding: 8px 10px;
  }
  .add {
    border: 0;
    border-radius: 12px;
    width: 48px;
    background: var(--accent);
    color: var(--accent-ink);
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }
  .add:disabled {
    opacity: 0.4;
  }
  .panel {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 16px;
    padding: 10px;
    margin-bottom: 8px;
    box-shadow: var(--shadow);
    max-height: 45dvh;
    overflow-y: auto;
  }
  .suggestions {
    padding: 4px;
  }
  .suggestion {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    width: 100%;
    border: 0;
    background: none;
    padding: 10px 12px;
    border-radius: 10px;
    text-align: left;
  }
  .suggestion:active {
    background: var(--chip);
  }
  .meta {
    font-size: 13px;
    color: var(--muted);
  }
</style>
