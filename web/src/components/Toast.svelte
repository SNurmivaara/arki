<script lang="ts">
  import { toast } from "../lib/toast.svelte";
</script>

{#if toast.current}
  {@const t = toast.current}
  <div class="toast" role="status">
    <span>{t.message}</span>
    {#if t.action}
      <button onclick={() => { t.action?.run(); toast.dismiss(); }}>{t.action.label}</button>
    {/if}
  </div>
{/if}

<style>
  .toast {
    position: fixed;
    left: 16px;
    right: 16px;
    max-width: 520px;
    margin: 0 auto;
    bottom: calc(var(--tabbar) + var(--safe-bottom) + 92px);
    background: var(--ink);
    color: var(--bg);
    border-radius: 14px;
    padding: 12px 8px 12px 16px;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 52px;
    z-index: 60;
    box-shadow: var(--shadow);
    animation: pop 0.18s ease-out;
  }
  span {
    flex: 1;
  }
  button {
    border: 0;
    background: none;
    color: var(--accent);
    font-weight: 700;
    padding: 8px 12px;
    filter: brightness(1.4);
  }
  @keyframes pop {
    from {
      transform: translateY(12px);
      opacity: 0;
    }
  }
</style>
