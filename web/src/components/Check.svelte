<script lang="ts">
  import Icon from "./Icon.svelte";
  let {
    checked = false,
    label,
    onclick,
    tone = "accent",
  }: { checked?: boolean; label: string; onclick: () => void; tone?: "accent" | "warn" } = $props();
</script>

<button class={["check", checked && "checked", tone === "warn" && "warn"]} data-no-drag aria-label={label} aria-pressed={checked}
  onclick={(e) => { e.stopPropagation(); onclick(); }}>
  <span class="ring"><Icon name="check" size={18} /></span>
</button>

<style>
  .check {
    border: 0;
    background: none;
    padding: 0;
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }
  .ring {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: 2px solid var(--muted);
    display: grid;
    place-items: center;
    color: transparent;
    transition: background 0.15s, border-color 0.15s, color 0.15s;
  }
  .warn .ring {
    border-color: var(--warn);
  }
  .check:active .ring {
    background: var(--accent-soft);
  }
  .checked .ring {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
</style>
