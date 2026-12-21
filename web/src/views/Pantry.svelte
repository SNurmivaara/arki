<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import SyncDot from "../components/SyncDot.svelte";
  import { takeOffList } from "../lib/actions";
  import { findItemByName, normalizeName } from "../lib/apply";
  import { dragToSection } from "../lib/dragsort";
  import type { Item } from "../lib/gen/Item";
  import { groupItems } from "../lib/queries";
  import { sync } from "../lib/sync.svelte";
  import { toast } from "../lib/toast.svelte";
  import { uuidv7 } from "../lib/uuid";
  import ItemSheet from "./ItemSheet.svelte";

  let query = $state("");
  let editing = $state<Item | null>(null);
  let dragging = $state(false);

  const items = $derived(Object.values(sync.data.items).filter((i) => i.pantry));
  const matches = $derived.by(() => {
    const q = normalizeName(query);
    return q ? items.filter((i) => normalizeName(i.name).includes(q)) : items;
  });
  const groups = $derived(groupItems(sync.data, matches, null, dragging));
  const exact = $derived(query.trim() ? findItemByName(sync.data, query) : undefined);

  function ranOut(item: Item) {
    sync.mutate({ kind: "item.set_state", data: { id: item.id, state: "need", shopping: false } });
    toast.show(`${item.name} added to the list`, {
      label: "Undo",
      run: () => sync.mutate({ kind: "item.set_state", data: { id: item.id, state: "have", shopping: false } }),
    });
  }

  // Remembered from shopping but not a staple yet, or brand new.
  function addToPantry() {
    const id = exact?.id ?? uuidv7();
    if (!exact) sync.mutate({ kind: "item.upsert", data: { id, name: query.trim(), section_id: null, state: "have" } });
    sync.mutate({ kind: "item.set_pantry", data: { id, pantry: true } });
    query = "";
  }

  function moveTo(itemId: string, sectionId: string | null) {
    const item = sync.data.items[itemId];
    if (!item || item.section_id === sectionId) return;
    sync.mutate({ kind: "item.upsert", data: { id: item.id, name: item.name, section_id: sectionId, state: null } });
  }
</script>

<div class="page">
  <header class="page-header">
    <h1>Pantry</h1>
    <SyncDot />
    <a class="icon-btn" href="#/settings" aria-label="Settings"><Icon name="settings" /></a>
  </header>

  <div class="search">
    <Icon name="search" size={20} />
    <input type="search" bind:value={query} placeholder="Search" aria-label="Search the pantry" />
  </div>

  {#if query.trim() && !exact?.pantry}
    <button class="btn block add" onclick={addToPantry}>
      <Icon name="plus" size={20} /> {exact?.name ?? query.trim()}
    </button>
  {/if}

  {#if items.length === 0}
    <div class="empty">
      <p>Nothing here yet.</p>
    </div>
  {/if}

  <div {@attach dragToSection({ ondrop: moveTo, ondragchange: (d) => (dragging = d) })}>
    {#each groups as group (group.id)}
      <section data-drop-section={group.id}>
        <h2 class="group-title">{group.name}</h2>
        {#if group.items.length}
          <div class="card">
            {#each group.items as item (item.id)}
              <div class={["row", item.state === "need" && "onlist"]} data-drag-id={item.id}>
                <button class="row-main plain" onclick={() => (editing = item)}>
                  <div class="row-title">{item.name}</div>
                </button>
                {#if item.state === "need"}
                  <button class="need on" data-no-drag aria-label="Take {item.name} off the list"
                    onclick={() => takeOffList(item)}>
                    <Icon name="check" size={16} /> On list
                  </button>
                {:else}
                  <button class="need" data-no-drag aria-label="Ran out of {item.name}, add to list"
                    onclick={() => ranOut(item)}>
                    Need
                  </button>
                {/if}
              </div>
            {/each}
          </div>
        {:else}
          <div class="drop-zone">Drop here</div>
        {/if}
      </section>
    {/each}
  </div>
</div>

{#if editing}
  <ItemSheet item={editing} onclose={() => (editing = null)} />
{/if}

<style>
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 0 12px;
    color: var(--muted);
  }
  .search input {
    border: 0;
    background: none;
    padding: 12px 0;
  }
  .add {
    margin-top: 12px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }
  .plain {
    border: 0;
    background: none;
    padding: 6px 0;
    text-align: left;
  }
  /* Same spot and size in both states, so the row doesn't jump when tapped. */
  .need {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-width: 92px;
    min-height: 40px;
    padding: 0 14px;
    border: 1.5px solid var(--accent);
    border-radius: 999px;
    background: none;
    color: var(--accent);
    font-size: 15px;
    font-weight: 600;
    white-space: nowrap;
  }
  .need.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
</style>
