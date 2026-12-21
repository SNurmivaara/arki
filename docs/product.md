# Arki v1: product spec

## Why

Sharing chores and groceries across a household's phones is clumsy with what's out there. Google Tasks can't really repeat chores, Todoist and friends are built for projects, and Google Keep is a list with no memory. Arki does just the household part: the few things needed, nothing else.

## Principles

- **One household.** No accounts, teams, sharing settings or permissions.
- **Simple enough for anyone.** Big tap targets, no jargon, nothing to configure before it's useful.
- **The pantry is need/have, not counts.** Counting what's in the fridge never stays accurate, but "we're out of coffee" does.
- **One nudge a day.** A morning notification listing what's due. Nothing due, no notification.
- **Offline is normal.** Supermarket basements have no signal, so everything works offline and syncs afterwards.

## Not in v1 (on purpose)

Assigning chores to a person, priorities, labels, projects, snoozing, quantities with units, expiry dates, recipes, meal plans, multiple households, per-task reminders, languages other than English, and a Claude/MCP integration. The API is name-friendly so MCP can come later.

## Chores

- Grouped as **Overdue · Today · This week · Later · Someday**, plus a collapsed **Done recently**. Empty groups are hidden.
- Each row shows a check button, the title, and a line like "every week · done 6 d ago by A".
- Ticking a task reschedules it and shows "Next: Tue 29.12 · Undo".
- Task kinds:
  - **Repeats**, every N days, weeks or months, counted one of two ways:
    - **From when it's done** (default): watered late on Tuesday, so the next one is due a week from Tuesday.
    - **A fixed schedule**: weekdays (e.g. Mon + Thu) or a day of the month (31 becomes the last day). Late completions don't shift it, and missed occurrences don't pile up.
  - **On a date**: a one-off.
  - **Someday**: no date.
- Each task can have a note.
- Editing a task shows its last five completions: who did it, and when.

## Shopping

- A store picker at the top, one pill that opens the phone's own list: **All stores** and each store you add. Each store has its own section order, and the chosen store is remembered per phone. A store can hide sections it doesn't have (no pharmacy at the supermarket). Their items then sit in a collapsed **Not at {store}** group at the bottom, so nothing gets lost. Unsorted items show in every store.
- Sections start from a default set and are edited in Settings.
- Adding items:
  - The add bar sits at the bottom, within thumb reach, and autocompletes from everything you've bought before.
  - A brand-new item goes into **Unsorted** at the top of the list without asking. Hold it and drag it to its section (a mouse can just drag). From then on the item remembers its section.
  - An item can carry an optional note ("2", "1.5 l skimmed"). The note is cleared when the item is bought.
- Ticking an item moves it to **In cart** and it counts as *have* in the Pantry. Every phone shares the cart, so when you shop together you see what's already in the basket, and a mis-tap can be undone.
- An item added by mistake (or bought somewhere else) comes off the list with **Take off the list** in its sheet. It skips the cart.
- A shopping trip ends on its own: anything ticked more than 3 hours ago leaves the cart. **Done shopping** ends it right away on every phone. Items marked *have* from the Pantry never show up in the cart.

## Pantry

- The staples you always keep at home (flour, coffee, rice), grouped by section and searchable. One-off ingredients are still remembered for the shopping list (section, suggestions) but stay out of the pantry.
- An item becomes a staple with **Keep in pantry** in its sheet, or by searching for it in the pantry and tapping **+**.
- Each staple has one button that toggles: **Need** when something runs out puts it on the list, and it turns into a filled **✓ On list**. Tapping that takes it off the list again.
- Items can be renamed, dragged to another section, or forgotten.

## Devices and reminders

- **Pairing**:
  - Settings → Advanced → Devices → Add a device → choose who the device belongs to → share the link or show the QR or 6-character code.
  - The code works once and is valid for 30 minutes.
  - A paired phone stays paired, because the session renews itself whenever the app is used. It only ends when the device is removed in Settings or the app's data is deleted.
- **Morning reminder**: on or off per phone, with a time of day and a test button.

## Ideas for later

- A Claude/MCP server ("add oat milk and eggs", "what chores are overdue").
- Suggesting items that are usually bought around now, based on the op log.
- Rotating a chore between people.
