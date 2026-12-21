<script lang="ts">
  import { redeemPairCode } from "../lib/sync.svelte";

  let { message = "" }: { message?: string } = $props();
  let code = $state("");
  let busy = $state(false);
  let error = $state("");
  $effect(() => {
    error = message;
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = "";
    try {
      await redeemPairCode(code);
      history.replaceState(null, "", "/#/chores");
      location.reload();
    } catch (err) {
      error = (err as Error).message;
    } finally {
      busy = false;
    }
  }
</script>

<main>
  <img src="/icons/icon-192.png" alt="" width="88" height="88" />
  <h1>Arki</h1>
  <form onsubmit={submit}>
    <label class="field">
      <span>Pairing code</span>
      <input bind:value={code} placeholder="ABC234" maxlength="8" autocapitalize="characters" autocomplete="one-time-code"
        spellcheck="false" inputmode="text" class="code" />
    </label>
    {#if error}<p class="error">{error}</p>{/if}
    <button class="btn primary block" disabled={busy || code.replace(/\W/g, "").length < 6}>Pair this device</button>
  </form>
  <p class="hint">On a paired phone: <strong>Settings → Advanced → Devices</strong></p>
</main>

<style>
  main {
    max-width: 400px;
    margin: 0 auto;
    padding: 56px 24px;
    text-align: center;
  }
  img {
    border-radius: 22px;
  }
  h1 {
    margin: 12px 0 0;
  }
  form {
    margin: 32px 0 16px;
    text-align: left;
  }
  .code {
    font-size: 28px;
    letter-spacing: 0.25em;
    text-align: center;
    text-transform: uppercase;
    font-family: ui-monospace, monospace;
  }
  .error {
    color: var(--warn);
  }
</style>
