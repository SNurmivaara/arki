<script lang="ts">
  import { sync } from "../lib/sync.svelte";

  // Connecting on open and saving after a tap take a moment; only show either if it drags on.
  const troubled = $derived(!!sync.pending || !sync.live);
  let lasting = $state(false);
  $effect(() => {
    if (!troubled) {
      lasting = false;
      return;
    }
    const timer = setTimeout(() => (lasting = true), 4000);
    return () => clearTimeout(timer);
  });
  const label = $derived(
    !sync.online
      ? sync.pending
        ? `Offline · ${sync.pending} waiting`
        : "Offline"
      : sync.pending
        ? "Saving…"
        : sync.live
          ? "Live"
          : "Connecting…",
  );
</script>

<!-- Silent when everything is fine; only speaks up when changes aren't reaching the other phone. -->
{#if !sync.online || (troubled && lasting)}
  <a class={["sync", !sync.online && "off"]} href="#/settings" title={label}>
    <span class="dot"></span>
    <span class="label">{label}</span>
  </a>
{/if}

<style>
  .sync {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    color: var(--muted);
    text-decoration: none;
    padding: 6px 8px;
  }
  .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--muted);
  }
  .off .dot {
    background: var(--warn);
  }
</style>
