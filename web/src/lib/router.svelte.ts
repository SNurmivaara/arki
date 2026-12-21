export type Tab = "chores" | "shopping" | "pantry" | "settings";
const TABS: Tab[] = ["chores", "shopping", "pantry", "settings"];

function parse(): Tab {
  const name = location.hash.replace(/^#\/?/, "").split("/")[0] as Tab;
  return TABS.includes(name) ? name : "chores";
}

class Router {
  tab = $state<Tab>(parse());
  /** Last non-settings tab, where Settings' back arrow returns to. */
  previous = $state<Exclude<Tab, "settings">>("chores");
  constructor() {
    window.addEventListener("hashchange", () => {
      if (this.tab !== "settings") this.previous = this.tab;
      this.tab = parse();
    });
  }
  go(tab: Tab): void {
    location.hash = `#/${tab}`;
  }
}

export const router = new Router();
