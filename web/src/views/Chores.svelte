<script lang="ts">
  import Check from "../components/Check.svelte";
  import Icon from "../components/Icon.svelte";
  import SyncDot from "../components/SyncDot.svelte";
  import { ago, diffDays, friendly, today } from "../lib/dates";
  import type { Task } from "../lib/gen/Task";
  import { groupTasks, lastCompletion, memberName } from "../lib/queries";
  import { describe } from "../lib/recurrence";
  import { sync } from "../lib/sync.svelte";
  import { toast } from "../lib/toast.svelte";
  import { uuidv7 } from "../lib/uuid";
  import TaskSheet from "./TaskSheet.svelte";

  let now = $state(today());
  let editing = $state<Task | null | undefined>(undefined);
  let checking = $state<Record<string, boolean>>({});
  let showDone = $state(false);

  // Roll "today" over if the app stays open past midnight.
  $effect(() => {
    const timer = setInterval(() => (now = today()), 60_000);
    return () => clearInterval(timer);
  });

  const groups = $derived(groupTasks(sync.data, now));
  const subs = $derived(Object.fromEntries(Object.values(sync.data.tasks).map((t) => [t.id, subline(t)])));
  const openCount = $derived(
    groups.overdue.length + groups.today.length + groups.week.length + groups.later.length + groups.someday.length,
  );

  function complete(task: Task) {
    checking[task.id] = true;
    setTimeout(() => {
      delete checking[task.id];
      const completion_id = uuidv7();
      sync.mutate({
        kind: "task.complete",
        data: { id: task.id, completion_id, due: task.due_date, done_on: now },
      });
      const next = sync.data.tasks[task.id]?.due_date;
      const message = task.repeat && next ? `Next: ${friendly(next, now)}` : "Done";
      toast.show(message, {
        label: "Undo",
        run: () => sync.mutate({ kind: "task.uncomplete", data: { completion_id } }),
      });
    }, 300);
  }

  function reopen(task: Task) {
    const last = lastCompletion(sync.data, task.id);
    if (last) sync.mutate({ kind: "task.uncomplete", data: { completion_id: last.id } });
  }

  function subline(task: Task): { late: string; text: string; warn: boolean } {
    const parts: string[] = [];
    let late = "";
    if (task.due_date && task.due_date < now) {
      const days = diffDays(now, task.due_date);
      late = days === 1 ? "1 day late" : `${days} days late`;
    }
    if (task.repeat) {
      parts.push(describe(task.repeat));
      const last = lastCompletion(sync.data, task.id);
      if (last) parts.push(`${memberName(sync.data, last.member_id)} ${ago(last.done_on, now)}`);
    }
    if (task.note) parts.push(task.note.split("\n")[0]);
    return { late, text: parts.join(" · "), warn: !!late };
  }
</script>

<div class="page">
  <header class="page-header">
    <h1>Chores</h1>
    <SyncDot />
    <a class="icon-btn" href="#/settings" aria-label="Settings"><Icon name="settings" /></a>
  </header>

  {#snippet rows(tasks: Task[], showDate: boolean)}
    <div class="card">
      {#each tasks as task (task.id)}
        <div class={["row", checking[task.id] && "leaving"]}>
          <Check checked={!!checking[task.id]} label="Mark {task.title} done" tone={subs[task.id]?.warn ? "warn" : "accent"}
            onclick={() => complete(task)} />
          <button class="row-main plain" onclick={() => (editing = task)}>
            <div class="row-title">{task.title}</div>
            {#if subs[task.id]?.late || subs[task.id]?.text}
              <div class="row-sub">
                {#if subs[task.id].late}<span class="late">{subs[task.id].late}</span>{#if subs[task.id].text}{" · "}{/if}{/if}{subs[task.id].text}
              </div>
            {/if}
          </button>
          {#if showDate && task.due_date}
            <span class="when">{friendly(task.due_date, now)}</span>
          {/if}
        </div>
      {/each}
    </div>
  {/snippet}

  {#if openCount === 0 && groups.done.length === 0}
    <div class="empty">
      <p>Nothing to do.</p>
    </div>
  {/if}

  {#if groups.overdue.length}
    <h2 class="group-title warn">Overdue</h2>
    {@render rows(groups.overdue, false)}
  {/if}
  {#if groups.today.length}
    <h2 class="group-title">Today</h2>
    {@render rows(groups.today, false)}
  {:else if openCount > 0 && groups.overdue.length === 0}
    <p class="all-clear">Nothing due today 🌿</p>
  {/if}
  {#if groups.week.length}
    <h2 class="group-title">This week</h2>
    {@render rows(groups.week, true)}
  {/if}
  {#if groups.later.length}
    <h2 class="group-title">Later</h2>
    {@render rows(groups.later, true)}
  {/if}
  {#if groups.someday.length}
    <h2 class="group-title">Someday</h2>
    {@render rows(groups.someday, false)}
  {/if}
  {#if groups.done.length}
    <button class="group-title toggle" onclick={() => (showDone = !showDone)}>
      Done recently ({groups.done.length}) {showDone ? "▾" : "▸"}
    </button>
    {#if showDone}
      <div class="card">
        {#each groups.done as task (task.id)}
          <div class="row done">
            <Check checked label="Mark {task.title} not done" onclick={() => reopen(task)} />
            <button class="row-main plain" onclick={() => (editing = task)}>
              <div class="row-title">{task.title}</div>
            </button>
          </div>
        {/each}
      </div>
    {/if}
  {/if}
</div>

<button class="fab" aria-label="New chore" onclick={() => (editing = null)}><Icon name="plus" size={28} /></button>

{#if editing !== undefined}
  <TaskSheet task={editing} onclose={() => (editing = undefined)} />
{/if}

<style>
  .plain {
    border: 0;
    background: none;
    padding: 6px 0;
    text-align: left;
  }
  .when {
    font-size: 14px;
    color: var(--muted);
    white-space: nowrap;
  }
  .late {
    color: var(--warn);
    font-weight: 550;
  }
  .leaving {
    opacity: 0.5;
    transition: opacity 0.3s;
  }
  .done .row-title {
    text-decoration: line-through;
    color: var(--muted);
  }
  .toggle {
    border: 0;
    background: none;
    padding: 0;
  }
  .all-clear {
    color: var(--muted);
    margin: 20px 4px 4px;
  }
</style>
