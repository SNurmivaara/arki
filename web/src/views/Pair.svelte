<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import { isIOS, isStandalone } from "../lib/platform";
  import { redeemPairCode, sync } from "../lib/sync.svelte";
  import Unpaired from "./Unpaired.svelte";

  let { code, ondone }: { code: string; ondone: () => void } = $props();
  let stage = $state<"working" | "install" | "error">("working");
  let error = $state("");

  async function redeem() {
    stage = "working";
    try {
      // An app installed from an invite keeps the invite as its start page, so
      // it opens here on every cold start, long after the code was used. A
      // paired device ignores the invite rather than burn it and fail.
      await sync.start();
      if (sync.status !== "ready") await redeemPairCode(code);
      history.replaceState(null, "", "/#/chores");
      ondone();
    } catch (e) {
      error = (e as Error).message;
      stage = "error";
    }
  }

  onMount(() => {
    // On iPhone the home-screen app has its own cookies, separate from Safari's.
    // Pairing here would pair Safari, not the app, so install first.
    if (isIOS() && !isStandalone()) stage = "install";
    else void redeem();
  });
</script>

{#if stage === "install"}
  <main class="welcome">
    <img src="/icons/icon-192.png" alt="" width="88" height="88" />
    <h1>Add Arki to your Home Screen</h1>
    <ol>
      <li><span class="step">1</span> Tap the <strong>Share</strong> button <span class="inline"><Icon name="share" size={18} /></span> in Safari's toolbar.</li>
      <li><span class="step">2</span> Choose <strong>Add to Home Screen</strong>, then <strong>Add</strong>.</li>
      <li><span class="step">3</span> Open <strong>Arki</strong> from your Home Screen.</li>
    </ol>
    <button class="link" onclick={redeem}>Use it in Safari instead</button>
  </main>
{:else if stage === "working"}
  <main class="welcome"><p>Pairing this device…</p></main>
{:else}
  <Unpaired message={error} />
{/if}

<style>
  .welcome {
    max-width: 440px;
    margin: 0 auto;
    padding: 48px 24px;
    text-align: center;
  }
  img {
    border-radius: 22px;
  }
  h1 {
    margin: 16px 0 8px;
  }
  ol {
    list-style: none;
    padding: 0;
    margin: 28px 0;
    text-align: left;
    display: grid;
    gap: 16px;
  }
  li {
    display: flex;
    gap: 12px;
    align-items: baseline;
  }
  .step {
    flex-shrink: 0;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-ink);
    display: inline-grid;
    place-items: center;
    font-weight: 700;
  }
  .inline {
    display: inline-grid;
    vertical-align: middle;
    color: var(--accent);
  }
  .link {
    border: 0;
    background: none;
    color: var(--muted);
    text-decoration: underline;
    padding: 12px;
  }
</style>
