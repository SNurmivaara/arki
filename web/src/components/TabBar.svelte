<script lang="ts">
  import { router, type Tab } from "../lib/router.svelte";
  import { sync } from "../lib/sync.svelte";
  import Icon from "./Icon.svelte";

  const tabs: { id: Tab; label: string }[] = [
    { id: "chores", label: "Chores" },
    { id: "shopping", label: "Shopping" },
    { id: "pantry", label: "Pantry" },
  ];
  const needCount = $derived(Object.values(sync.data.items).filter((i) => i.state === "need").length);
</script>

<nav>
  {#each tabs as tab (tab.id)}
    <a class={[router.tab === tab.id && "on"]} href="#/{tab.id}" aria-current={router.tab === tab.id ? "page" : undefined}>
      <span class="icon">
        <Icon name={tab.id} />
        {#if tab.id === "shopping" && needCount > 0}<span class="badge">{needCount}</span>{/if}
      </span>
      <span>{tab.label}</span>
    </a>
  {/each}
</nav>

<style>
  nav {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    height: calc(var(--tabbar) + var(--safe-bottom));
    padding-bottom: var(--safe-bottom);
    display: flex;
    background: color-mix(in srgb, var(--surface) 92%, transparent);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    border-top: 1px solid var(--line);
    z-index: 20;
  }
  a {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
    text-decoration: none;
  }
  a.on {
    color: var(--accent);
  }
  .icon {
    position: relative;
    display: grid;
  }
  .badge {
    position: absolute;
    top: -6px;
    right: -12px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 11px;
    min-width: 18px;
    height: 18px;
    border-radius: 9px;
    display: grid;
    place-items: center;
    padding: 0 4px;
  }
</style>
