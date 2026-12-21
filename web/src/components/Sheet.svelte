<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } = $props();

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }
</script>

<svelte:window {onkeydown} />

<div class="backdrop" onclick={onclose} role="presentation"></div>
<div class="sheet" role="dialog" aria-modal="true" aria-label={title}>
  <header>
    <h2>{title}</h2>
    <button class="icon-btn" aria-label="Close" onclick={onclose}><Icon name="x" /></button>
  </header>
  <div class="body">
    {@render children()}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.35);
    z-index: 40;
    animation: fade 0.15s ease-out;
  }
  .sheet {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    max-width: 640px;
    margin: 0 auto;
    max-height: calc(100dvh - var(--safe-top) - 24px);
    background: var(--bg);
    border-radius: 20px 20px 0 0;
    z-index: 41;
    display: flex;
    flex-direction: column;
    box-shadow: var(--shadow);
    animation: rise 0.2s ease-out;
  }
  header {
    display: flex;
    align-items: center;
    padding: 12px 8px 4px 20px;
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: 20px;
  }
  .body {
    overflow-y: auto;
    padding: 8px 20px calc(20px + var(--safe-bottom));
  }
  @keyframes rise {
    from {
      transform: translateY(40px);
      opacity: 0;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
