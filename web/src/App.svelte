<script lang="ts">
  import { onMount } from "svelte";
  import TabBar from "./components/TabBar.svelte";
  import Toast from "./components/Toast.svelte";
  import { router } from "./lib/router.svelte";
  import { sync } from "./lib/sync.svelte";
  import Chores from "./views/Chores.svelte";
  import Pair from "./views/Pair.svelte";
  import Pantry from "./views/Pantry.svelte";
  import Settings from "./views/Settings.svelte";
  import Shopping from "./views/Shopping.svelte";
  import Unpaired from "./views/Unpaired.svelte";

  const match = location.pathname.match(/^\/pair\/([A-Za-z0-9-]+)/);
  let pairCode = $state<string | null>(match ? match[1] : null);

  onMount(() => {
    if (!pairCode) void sync.start();

    // Keep the add bar above the on-screen keyboard (iOS doesn't resize the layout).
    const vv = window.visualViewport;
    if (!vv) return;
    const update = () => {
      const kb = Math.max(0, window.innerHeight - vv.height - vv.offsetTop);
      document.documentElement.style.setProperty("--kb", `${kb}px`);
      document.documentElement.classList.toggle("kb-open", kb > 80);
    };
    vv.addEventListener("resize", update);
    vv.addEventListener("scroll", update);
    return () => {
      vv.removeEventListener("resize", update);
      vv.removeEventListener("scroll", update);
    };
  });
</script>

{#if pairCode}
  <Pair code={pairCode} ondone={() => (pairCode = null)} />
{:else if sync.status === "loading"}
  <div class="splash"><img src="/icons/icon-192.png" alt="Arki" width="72" height="72" /></div>
{:else if sync.status === "unpaired"}
  <Unpaired />
{:else}
  {#if router.tab === "chores"}
    <Chores />
  {:else if router.tab === "shopping"}
    <Shopping />
  {:else if router.tab === "pantry"}
    <Pantry />
  {:else}
    <Settings />
  {/if}
  <TabBar />
{/if}
<Toast />

<style>
  .splash {
    min-height: 80dvh;
    display: grid;
    place-items: center;
  }
  .splash img {
    border-radius: 18px;
    opacity: 0.8;
  }
</style>
