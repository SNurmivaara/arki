<script lang="ts">
  import { sortedSections } from "../lib/queries";
  import { sync } from "../lib/sync.svelte";

  let { selected, onpick }: { selected?: string | null; onpick: (id: string | null) => void } = $props();
  const sections = $derived(sortedSections(sync.data));
</script>

<div class="chips">
  {#each sections as s (s.id)}
    <button type="button" class={["chip", selected === s.id && "on"]} onclick={() => onpick(s.id)}>{s.name}</button>
  {/each}
  <button type="button" class={["chip", selected === null && "on"]} onclick={() => onpick(null)}>Unsorted</button>
</div>

<style>
  .chip {
    font-size: 14px;
  }
</style>
