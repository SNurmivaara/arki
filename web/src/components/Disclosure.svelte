<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  let {
    title,
    summary = "",
    open = $bindable(false),
    children,
  }: { title: string; summary?: string; open?: boolean; children?: Snippet } = $props();
</script>

<div class={["disclosure", open && "open"]}>
  {#if children}
    <button class="head" aria-expanded={open} onclick={() => (open = !open)}>
      <span class="title">{title}</span>
      {#if summary}<span class="summary">{summary}</span>{/if}
      <span class="chevron"><Icon name="chevron" size={18} /></span>
    </button>
    {#if open}
      <div class="content">{@render children()}</div>
    {/if}
  {:else}
    <div class="head">
      <span class="title">{title}</span>
      {#if summary}<span class="summary">{summary}</span>{/if}
    </div>
  {/if}
</div>

<style>
  .disclosure + :global(.disclosure) {
    border-top: 1px solid var(--line);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 56px;
    padding: 8px 12px 8px 16px;
    border: 0;
    background: none;
    text-align: left;
  }
  .title {
    flex: 1;
    font-weight: 600;
  }
  .summary {
    color: var(--muted);
    font-size: 15px;
    text-align: right;
    max-width: 55%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chevron {
    display: grid;
    color: var(--muted);
    transition: transform 0.15s;
  }
  .open .chevron {
    transform: rotate(90deg);
  }
  .content {
    border-top: 1px solid var(--line);
    background: color-mix(in srgb, var(--bg) 50%, var(--surface));
  }
</style>
