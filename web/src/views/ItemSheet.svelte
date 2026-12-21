<script lang="ts">
  import { untrack } from "svelte";
  import SectionPicker from "../components/SectionPicker.svelte";
  import Sheet from "../components/Sheet.svelte";
  import { takeOffList } from "../lib/actions";
  import { findItemByName } from "../lib/apply";
  import type { Item } from "../lib/gen/Item";
  import { sync } from "../lib/sync.svelte";

  let { item, onclose }: { item: Item; onclose: () => void } = $props();

  const initial = untrack(() => item);
  let name = $state(initial.name);
  let note = $state(initial.note);
  let section = $state<string | null>(initial.section_id);
  let pantry = $state(initial.pantry);
  let confirmForget = $state(false);
  let error = $state("");

  function save(e: SubmitEvent) {
    e.preventDefault();
    const clash = findItemByName(sync.data, name);
    if (clash && clash.id !== item.id) {
      error = `"${clash.name}" already exists`;
      return;
    }
    if (name.trim() !== item.name || section !== item.section_id) {
      sync.mutate({ kind: "item.upsert", data: { id: item.id, name: name.trim(), section_id: section, state: null } });
    }
    if (pantry !== item.pantry) {
      sync.mutate({ kind: "item.set_pantry", data: { id: item.id, pantry } });
    }
    if (item.state === "need" && note.trim() !== item.note) {
      sync.mutate({ kind: "item.set_note", data: { id: item.id, note: note.trim() } });
    }
    onclose();
  }

  function offList() {
    takeOffList(item);
    onclose();
  }

  function forget() {
    if (!confirmForget) {
      confirmForget = true;
      return;
    }
    sync.mutate({ kind: "item.delete", data: { id: item.id } });
    onclose();
  }
</script>

<Sheet title={item.name} {onclose}>
  <form onsubmit={save}>
    <label class="field">
      <span>Name</span>
      <input bind:value={name} maxlength="100" oninput={() => (error = "")} />
      {#if error}<span class="error">{error}</span>{/if}
    </label>
    {#if item.state === "need"}
      <label class="field">
        <span>Note</span>
        <input bind:value={note} placeholder="2, 1.5 l skimmed…" maxlength="200" />
      </label>
    {/if}
    <label class="switch-row">
      <span>Keep in pantry</span>
      <input type="checkbox" class="switch" role="switch" bind:checked={pantry} />
    </label>
    <div class="field">
      <span>Section</span>
      <SectionPicker selected={section} onpick={(id) => (section = id)} />
    </div>
    <button class="btn primary block" type="submit" disabled={!name.trim()}>Save</button>
  </form>
  {#if item.state === "need"}
    <button class="btn block secondary-action" onclick={offList}>Take off the list</button>
  {/if}
  <button class="btn danger block secondary-action" onclick={forget}>
    {confirmForget ? "Tap again to forget it" : "Forget this item"}
  </button>
</Sheet>

<style>
  .switch-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 48px;
    margin-bottom: 12px;
  }
  .secondary-action {
    margin-top: 12px;
  }
  .error {
    color: var(--warn);
    font-size: 14px;
  }
</style>
