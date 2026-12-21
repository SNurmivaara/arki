import type { Item } from "./gen/Item";
import { sync } from "./sync.svelte";
import { toast } from "./toast.svelte";

// Added by mistake, or bought elsewhere: off the list without going in the cart.
export function takeOffList(item: Item): void {
  const { id, name, note } = item;
  sync.mutate({ kind: "item.set_state", data: { id, state: "have", shopping: false } });
  toast.show(`${name} taken off the list`, {
    label: "Undo",
    run: () => {
      sync.mutate({ kind: "item.set_state", data: { id, state: "need", shopping: false } });
      if (note) sync.mutate({ kind: "item.set_note", data: { id, note } });
    },
  });
}
