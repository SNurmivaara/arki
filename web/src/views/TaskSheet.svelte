<script lang="ts">
  import { untrack } from "svelte";
  import Sheet from "../components/Sheet.svelte";
  import { ago, friendly, parts, today, weekday, WEEKDAYS } from "../lib/dates";
  import type { Repeat } from "../lib/gen/Repeat";
  import type { RepeatMode } from "../lib/gen/RepeatMode";
  import type { Task } from "../lib/gen/Task";
  import type { Unit } from "../lib/gen/Unit";
  import { completionsFor, memberName } from "../lib/queries";
  import { firstDue } from "../lib/recurrence";
  import { sync } from "../lib/sync.svelte";
  import { uuidv7 } from "../lib/uuid";

  let { task, onclose }: { task: Task | null; onclose: () => void } = $props();

  const now = today();
  // The form edits a copy; later sync updates to the task don't overwrite typing.
  const initial = untrack(() => task);
  const r = initial?.repeat;
  let title = $state(initial?.title ?? "");
  let note = $state(initial?.note ?? "");
  let when = $state<"someday" | "date" | "repeat">(
    !initial ? "repeat" : r ? "repeat" : initial.due_date ? "date" : "someday",
  );
  let date = $state(initial?.due_date ?? now);
  let every = $state(r?.every ?? 1);
  let unit = $state<Unit>(r?.unit ?? "week");
  let mode = $state<RepeatMode>(r?.mode ?? "after_done");
  let weekdays = $state<number[]>(r?.weekdays?.length ? [...r.weekdays] : [weekday(initial?.due_date ?? now)]);
  let monthDay = $state(r?.month_day ?? parts(initial?.due_date ?? now)[2]);
  let start = $state(initial?.due_date ?? now);
  let confirmDelete = $state(false);

  const history = $derived(task ? completionsFor(sync.data, task.id) : []);

  const repeat = $derived<Repeat>({
    every: Math.max(1, Math.min(365, Math.round(every) || 1)),
    unit,
    mode,
    weekdays: mode === "fixed" && unit === "week" ? [...weekdays].sort() : [],
    month_day: mode === "fixed" && unit === "month" ? monthDay : null,
    anchor: start,
  });
  const nextDue = $derived(when === "repeat" ? firstDue(repeat, start) : null);

  function toggleDay(d: number) {
    weekdays = weekdays.includes(d) ? (weekdays.length > 1 ? weekdays.filter((x) => x !== d) : weekdays) : [...weekdays, d];
  }

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (!title.trim()) return;
    sync.mutate({
      kind: "task.upsert",
      data: {
        id: task?.id ?? uuidv7(),
        title: title.trim(),
        note: note.trim(),
        repeat: when === "repeat" ? repeat : null,
        due_date: when === "repeat" ? nextDue : when === "date" ? date : null,
      },
    });
    onclose();
  }

  function remove() {
    if (!task) return;
    if (!confirmDelete) {
      confirmDelete = true;
      return;
    }
    sync.mutate({ kind: "task.delete", data: { id: task.id } });
    onclose();
  }
</script>

<Sheet title={task ? "Edit chore" : "New chore"} {onclose}>
  <form onsubmit={save}>
    <label class="field">
      <span>What</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={title} placeholder="Water the plants" autofocus={!task} maxlength="200" enterkeyhint="done" />
    </label>

    <div class="field">
      <span>When</span>
      <div class="segmented" role="radiogroup" aria-label="When">
        <button class={[when === "repeat" && "on"]} type="button" onclick={() => (when = "repeat")}>Repeats</button>
        <button class={[when === "date" && "on"]} type="button" onclick={() => (when = "date")}>On a date</button>
        <button class={[when === "someday" && "on"]} type="button" onclick={() => (when = "someday")}>Someday</button>
      </div>
    </div>

    {#if when === "date"}
      <label class="field">
        <span>Due</span>
        <input type="date" bind:value={date} required />
      </label>
    {:else if when === "repeat"}
      <div class="field">
        <span>Every</span>
        <div class="every">
          <input type="number" inputmode="numeric" min="1" max="365" bind:value={every} aria-label="Interval" />
          <div class="segmented">
            <button class={[unit === "day" && "on"]} type="button" onclick={() => (unit = "day")}>{every === 1 ? "day" : "days"}</button>
            <button class={[unit === "week" && "on"]} type="button" onclick={() => (unit = "week")}>{every === 1 ? "week" : "weeks"}</button>
            <button class={[unit === "month" && "on"]} type="button" onclick={() => (unit = "month")}>{every === 1 ? "month" : "months"}</button>
          </div>
        </div>
      </div>

      <div class="field">
        <span>Next one counts from</span>
        <div class="segmented">
          <button class={[mode === "after_done" && "on"]} type="button" onclick={() => (mode = "after_done")}>When it's done</button>
          <button class={[mode === "fixed" && "on"]} type="button" onclick={() => (mode = "fixed")}>A fixed schedule</button>
        </div>
      </div>

      {#if mode === "fixed" && unit === "week"}
        <div class="field">
          <span>On</span>
          <div class="chips days">
            {#each WEEKDAYS as name, i (name)}
              <button type="button" class={["chip", weekdays.includes(i + 1) && "on"]} onclick={() => toggleDay(i + 1)}>
                {name}
              </button>
            {/each}
          </div>
        </div>
      {:else if mode === "fixed" && unit === "month"}
        <label class="field">
          <span>On day of month</span>
          <input type="number" inputmode="numeric" min="1" max="31" bind:value={monthDay} />
        </label>
      {/if}

      <label class="field">
        <span>{task ? "Next due" : "Starting"}</span>
        <input type="date" bind:value={start} required />
      </label>
      {#if nextDue && nextDue !== start}
        <p class="hint next">First one: {friendly(nextDue, now)}</p>
      {/if}
    {/if}

    <label class="field">
      <span>Note</span>
      <textarea bind:value={note} rows="2" placeholder="Optional" maxlength="2000"></textarea>
    </label>

    <button class="btn primary block" type="submit" disabled={!title.trim()}>Save</button>
  </form>

  {#if task}
    {#if history.length}
      <h3 class="group-title">History</h3>
      <ul class="history">
        {#each history as c (c.id)}
          <li>{friendly(c.done_on, now)} · {memberName(sync.data, c.member_id)} <span class="hint">({ago(c.done_on, now)})</span></li>
        {/each}
      </ul>
    {/if}
    <button class="btn danger block delete" onclick={remove}>{confirmDelete ? "Tap again to delete" : "Delete chore"}</button>
  {/if}
</Sheet>

<style>
  .every {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .every input {
    width: 72px;
    text-align: center;
  }
  .every .segmented {
    flex: 1;
  }
  .days .chip {
    min-width: 52px;
  }
  .hint {
    margin: 2px 2px 0;
  }
  .next {
    margin: -8px 2px 16px;
  }
  .history {
    list-style: none;
    padding: 0;
    margin: 0 4px 16px;
    display: grid;
    gap: 6px;
  }
  .delete {
    margin-top: 12px;
  }
</style>
