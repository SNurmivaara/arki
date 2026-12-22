import { execFileSync } from "node:child_process";
import { E2E_DATABASE_URL, E2E_URL } from "./env";
import { devices, expect, test, type Browser, type BrowserContextOptions, type Page } from "@playwright/test";

// Two browser contexts act as two phones paired to the same household.
const run = Date.now().toString(36).slice(-4);

function cliPairCode(member: string): string {
  const out = execFileSync("../target/debug/arki", ["pair", "--member", member], {
    encoding: "utf8",
    env: { ...process.env, DATABASE_URL: E2E_DATABASE_URL, ARKI_PUBLIC_URL: E2E_URL },
  });
  return out.match(/type the code:\s+(\w{6})/)![1];
}

async function phone(browser: Browser, code: string, options: BrowserContextOptions = {}): Promise<Page> {
  const context = await browser.newContext(options);
  const page = await context.newPage();
  await page.goto(`/pair/${code}`);
  await expect(page.getByRole("heading", { name: "Chores" })).toBeVisible();
  return page;
}

async function addToList(page: Page, name: string) {
  await page.getByLabel("Add item").fill(name);
  await page.getByLabel("Add item").press("Enter");
}

function section(page: Page, name: string) {
  return page.locator("section", { has: page.getByRole("heading", { name, exact: true }) });
}

async function sectionOf(page: Page, itemName: string): Promise<string | null> {
  const body = await (await page.request.get("/api/sync?since=0")).json();
  const item = body.changes.items.find((i: { name: string }) => i.name === itemName);
  const sec = body.changes.sections.find((s: { id: string }) => s.id === item?.section_id);
  return sec?.name ?? null;
}

test("two phones stay in sync, also after being offline", async ({ browser }) => {
  const a = await phone(browser, cliPairCode(`Tester A ${run}`));
  const invite = await a.request.post("/api/pair-codes", {
    data: { new_member_name: `Tester B ${run}` },
    headers: { Origin: E2E_URL },
  });
  const b = await phone(browser, (await invite.json()).code);

  // Shopping list: add on A, appears on B live.
  await a.goto("/#/shopping");
  await b.goto("/#/shopping");
  const milk = `Oat milk ${run}`;
  await addToList(a, milk);
  await expect(b.getByRole("button", { name: `Got ${milk}` })).toBeVisible({ timeout: 3_000 });

  // Check off on B; it leaves A's list and shows in the shared cart on both.
  await b.getByRole("button", { name: `Got ${milk}` }).click();
  await expect(a.getByRole("button", { name: `Got ${milk}` })).toHaveCount(0, { timeout: 3_000 });
  const cart = (p: Page) => p.locator(".cart");
  await expect(cart(a).getByText(milk)).toBeVisible();
  await expect(cart(b).getByText(milk)).toBeVisible();

  // "Done shopping" on A ends the trip on B too.
  await a.getByRole("button", { name: "Done shopping" }).click();
  await expect(b.getByRole("button", { name: "Done shopping" })).toHaveCount(0, { timeout: 3_000 });

  // A goes offline in a basement store and checks off three things.
  const names = ["Bread", "Coffee", "Eggs"].map((n) => `${n} ${run}`);
  for (const n of names) await addToList(a, n);
  for (const n of names) await expect(b.getByRole("button", { name: `Got ${n}` })).toBeVisible();
  await a.context().setOffline(true);
  for (const n of names) await a.getByRole("button", { name: `Got ${n}` }).click();
  await expect(a.getByText("Offline · 3 waiting")).toBeVisible();
  await expect(b.getByRole("button", { name: `Got ${names[0]}` })).toBeVisible();
  await a.context().setOffline(false);
  for (const n of names) await expect(b.getByRole("button", { name: `Got ${n}` })).toHaveCount(0, { timeout: 25_000 });

  // A recurring chore completed on both phones while offline counts once.
  await a.goto("/#/chores");
  await b.goto("/#/chores");
  const chore = `Kastele kasvit ${run}`;
  await a.getByRole("button", { name: "New chore" }).click();
  await a.getByPlaceholder("Water the plants").fill(chore);
  await a.getByRole("button", { name: "Save" }).click();
  await expect(b.getByText(chore)).toBeVisible({ timeout: 3_000 });

  await a.context().setOffline(true);
  await b.context().setOffline(true);
  await a.getByRole("button", { name: `Mark ${chore} done` }).click();
  await b.getByRole("button", { name: `Mark ${chore} done` }).click();
  await expect(a.getByText(chore)).toBeVisible(); // moved to "This week"/"Later"
  await a.context().setOffline(false);
  await b.context().setOffline(false);

  await expect
    .poll(
      async () => {
        const res = await a.request.get("/api/sync?since=0");
        const body = await res.json();
        const task = body.changes.tasks.find((t: { title: string }) => t.title === chore);
        const completions = body.changes.completions.filter((c: { task_id: string }) => c.task_id === task.id);
        return completions.length;
      },
      { timeout: 25_000 },
    )
    .toBe(1);
});

test("unpaired browser sees the code screen and wrong codes are refused", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByLabel("Pairing code")).toBeVisible();
  await page.getByLabel("Pairing code").fill("AAAAAA");
  await page.getByRole("button", { name: "Pair this device" }).click();
  await expect(page.getByText("That code is wrong or has expired")).toBeVisible();
});

test("iPhone Safari is told to install before pairing", async ({ browser }) => {
  const context = await browser.newContext({
    userAgent:
      "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
  });
  const page = await context.newPage();
  const code = cliPairCode(`Tester C ${run}`);
  await page.goto(`/pair/${code}`);
  await expect(page.getByText("Add to Home Screen")).toBeVisible();
  // The per-invite manifest makes the installed app open the invite.
  const manifest = await page.evaluate(async () => {
    const href = document.querySelector('link[rel="manifest"]')!.getAttribute("href")!;
    return (await fetch(href)).json();
  });
  expect(manifest.start_url).toBe(`/pair/${code}`);
});

test("an app installed from an invite stays paired when it opens the used invite again", async ({ browser }) => {
  const code = cliPairCode(`Tester I ${run}`);
  const page = await phone(browser, code);
  // A cold start of the installed app goes back to its start_url: the invite.
  await page.goto(`/pair/${code}`);
  await expect(page.getByRole("heading", { name: "Chores" })).toBeVisible();
  await expect(page.getByLabel("Pairing code")).toHaveCount(0);
  expect((await page.request.get("/api/me")).status()).toBe(200);
});

test("an open page moves to a new release at the next quiet moment", async ({ browser }) => {
  // Without a service worker the page reloads by itself. With one, the new
  // worker's takeover does it, through the same quiet-moment rule. Chromium
  // fetches sw.js out of Playwright's reach, so that hand-off isn't faked here.
  const page = await phone(browser, cliPairCode(`Tester R ${run}`), { serviceWorkers: "block" });

  // A deploy: the server starts reporting another build.
  let release = "";
  await page.context().route("**/api/**", async (route) => {
    if (route.request().url().includes("/api/events")) return route.continue(); // never ends
    const response = await route.fetch();
    await route.fulfill({ response, headers: { ...response.headers(), "x-arki-build": release } });
  });
  const mark = () => page.evaluate(() => ((window as unknown as { stale?: boolean }).stale = true));
  const stale = () => page.evaluate(() => (window as unknown as { stale?: boolean }).stale === true);
  const syncNow = () => page.evaluate(() => window.dispatchEvent(new Event("online")));

  // In use: the new release waits for the next tab change.
  await page.getByRole("link", { name: "Shopping" }).click();
  await expect(page.getByRole("heading", { name: "Shopping", exact: true })).toBeVisible();
  await mark();
  release = "next-1";
  const synced = page.waitForResponse("**/api/sync**");
  await syncNow();
  await synced;
  await page.waitForTimeout(300);
  expect(await stale()).toBe(true);
  await page.getByRole("link", { name: "Pantry" }).click();
  await expect.poll(stale).toBe(false);
  await expect(page.getByRole("heading", { name: "Pantry", exact: true })).toBeVisible();

  // The reloaded page still doesn't match (this test never serves the new
  // bundle): it stays put instead of reloading again.
  await mark();
  await syncNow();
  await page.waitForTimeout(500);
  expect(await stale()).toBe(true);

  // Untouched since it opened: the next release reloads it straight away.
  release = "next-2";
  await syncNow();
  await expect.poll(stale).toBe(false);
  await expect(page.getByRole("heading", { name: "Pantry", exact: true })).toBeVisible();
});

test("settings opens from every tab and back returns there", async ({ browser }) => {
  const page = await phone(browser, cliPairCode(`Tester D ${run}`));
  for (const [tab, heading] of [["shopping", "Shopping"], ["pantry", "Pantry"], ["chores", "Chores"]]) {
    await page.goto(`/#/${tab}`);
    await page.getByRole("link", { name: "Settings" }).click();
    await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
    await page.getByRole("link", { name: "Back" }).click();
    await expect(page.getByRole("heading", { name: heading, exact: true })).toBeVisible();
  }
});

test("new items land in Unsorted and can be dragged to a section", async ({ browser }) => {
  // Mouse, on a desktop browser: no section prompt, then drag.
  const page = await phone(browser, cliPairCode(`Tester E ${run}`), {
    viewport: { width: 420, height: 1400 },
    isMobile: false,
    hasTouch: false,
  });
  await page.goto("/#/shopping");

  const apple = `Apple ${run}`;
  await addToList(page, apple);
  await expect(section(page, "Unsorted").getByRole("button", { name: `Got ${apple}` })).toBeVisible();
  const row = page.locator("[data-drag-id]", { hasText: apple });
  const from = (await row.boundingBox())!;
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2 + 20, { steps: 4 });
  const produce = (await section(page, "Produce").boundingBox())!;
  await page.mouse.move(produce.x + produce.width / 2, produce.y + 20, { steps: 10 });
  await page.mouse.up();
  await expect(section(page, "Produce").getByRole("button", { name: `Got ${apple}` })).toBeVisible();
  await expect.poll(() => sectionOf(page, apple)).toBe("Produce");

  // Remembered: tick it off, add it again, and it goes straight back to Produce.
  await page.getByRole("button", { name: `Got ${apple}` }).click();
  await addToList(page, apple);
  await expect(section(page, "Produce").getByRole("button", { name: `Got ${apple}` })).toBeVisible();

  // Touch, on a phone: hold, then drag with a finger.
  const mobile = await phone(browser, cliPairCode(`Tester F ${run}`), devices["Pixel 7"]);
  await mobile.goto("/#/shopping");
  const tofu = `Tofu ${run}`;
  await addToList(mobile, tofu);
  const cdp = await mobile.context().newCDPSession(mobile);
  const touch = (type: string, x: number, y: number) =>
    cdp.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y }] });
  const t = (await mobile.locator("[data-drag-id]", { hasText: tofu }).boundingBox())!;
  const x = t.x + t.width / 2;
  let y = t.y + t.height / 2;
  await touch("touchStart", x, y);
  await mobile.waitForTimeout(500); // long press
  await expect(mobile.locator(".drag-ghost")).toBeVisible();
  const bakery = (await section(mobile, "Bakery").boundingBox())!;
  const goal = bakery.y + 20;
  while (Math.abs(y - goal) > 10) {
    y += Math.sign(goal - y) * 10;
    await touch("touchMove", x, y);
  }
  await touch("touchEnd", x, y);
  await expect.poll(() => sectionOf(mobile, tofu)).toBe("Bakery");
  // The page didn't scroll away under the finger, and the item sheet didn't open.
  await expect(mobile.getByRole("dialog")).toHaveCount(0);
});

test("settings shows shopping setup first and hides the technical parts", async ({ browser }) => {
  const page = await phone(browser, cliPairCode(`Tester G ${run}`));
  await page.goto("/#/settings");
  const sections = page.getByRole("button", { name: /Shopping sections/ });
  await expect(sections).toHaveAttribute("aria-expanded", "false");
  await expect(page.getByRole("button", { name: /Devices/ })).toHaveCount(0);

  await page.getByRole("button", { name: /Stores/ }).click();
  await expect(page.getByRole("button", { name: "Order" }).first()).toBeVisible();

  await page.getByRole("button", { name: /Advanced/ }).click();
  const devices = page.getByRole("button", { name: /Devices/ });
  await expect(devices).toHaveAttribute("aria-expanded", "false");
  await expect(page.getByRole("button", { name: "Add a device" })).toHaveCount(0);
  await devices.click();
  await expect(page.getByRole("button", { name: "Add a device" })).toBeVisible();
});

test("a store can hide sections it doesn't have", async ({ browser }) => {
  const page = await phone(browser, cliPairCode(`Tester H ${run}`));
  const store = `Market ${run}`;
  const plasters = `Plasters ${run}`;

  // A new store, with Pharmacy hidden.
  await page.goto("/#/settings");
  await page.getByRole("button", { name: /Stores/ }).click();
  await page.getByPlaceholder("New store").fill(store);
  await page.getByRole("button", { name: "Add", exact: true }).last().click();
  await page.getByRole("button", { name: "Order" }).last().click();
  await page.getByRole("button", { name: `Hide Pharmacy at ${store}` }).click();
  await expect(page.getByRole("button", { name: `Show Pharmacy at ${store}` })).toBeVisible();

  // Put the plasters in Pharmacy.
  await page.goto("/#/shopping");
  await addToList(page, plasters);
  await page.getByRole("button", { name: plasters, exact: true }).click();
  await page.getByRole("button", { name: "Pharmacy", exact: true }).click();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(section(page, "Pharmacy").getByRole("button", { name: `Got ${plasters}` })).toBeVisible();

  // At the new store it's tucked away under "Not at", and can still be ticked off.
  await page.getByLabel("Store").selectOption({ label: store });
  await expect(section(page, "Pharmacy")).toHaveCount(0);
  const toggle = page.getByRole("button", { name: `Not at ${store} (1)` });
  await expect(page.getByRole("button", { name: `Got ${plasters}` })).toHaveCount(0);
  await toggle.click();
  await page.getByRole("button", { name: `Got ${plasters}` }).click();
  await expect(page.locator(".cart").getByText(plasters)).toBeVisible();
  await expect(toggle).toHaveCount(0);
});

test("only staples marked for the pantry show up there", async ({ browser }) => {
  const page = await phone(browser, cliPairCode(`Tester P ${run}`));
  const berries = `Strawberries ${run}`;

  // Bought once for a recipe: remembered, but not a pantry item.
  await page.goto("/#/shopping");
  await addToList(page, berries);
  await page.getByRole("button", { name: `Got ${berries}` }).click();
  await page.goto("/#/pantry");
  await expect(page.getByText(berries, { exact: true })).toHaveCount(0);

  // Searching finds the remembered item and adds it as a staple.
  await page.getByLabel("Search the pantry").fill(berries.toLowerCase());
  await page.getByRole("button", { name: berries }).click();
  await expect(page.getByText(berries, { exact: true })).toBeVisible();

  // And the item sheet takes it out again.
  await page.getByText(berries, { exact: true }).click();
  await page.getByRole("switch", { name: "Keep in pantry" }).uncheck();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText(berries, { exact: true })).toHaveCount(0);
});

test("an item added by mistake comes off the list without going in the cart", async ({ browser }) => {
  const page = await phone(browser, cliPairCode(`Tester Q ${run}`));
  const flour = `Flour ${run}`;
  const salt = `Salt ${run}`;

  await page.goto("/#/shopping");
  await addToList(page, flour);
  await addToList(page, salt);

  // From the Shopping list, through the item sheet.
  await page.getByText(salt, { exact: true }).click();
  await page.getByRole("button", { name: "Take off the list" }).click();
  await expect(page.getByRole("button", { name: `Got ${salt}` })).toHaveCount(0);
  await expect(page.getByRole("button", { name: `Put ${salt} back on the list` })).toHaveCount(0);

  // From the Pantry, by tapping the "on the list" tag.
  await page.getByText(flour, { exact: true }).click();
  await page.getByRole("switch", { name: "Keep in pantry" }).check();
  await page.getByRole("button", { name: "Save" }).click();
  await page.goto("/#/pantry");
  await page.getByRole("button", { name: `Take ${flour} off the list` }).click();
  await expect(page.getByRole("button", { name: `Ran out of ${flour}, add to list` })).toBeVisible();

  // Undo puts it back.
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(page.getByRole("button", { name: `Take ${flour} off the list` })).toBeVisible();
});

async function dragGrip(page: Page, grip: string, onto: string) {
  const from = (await page.getByRole("button", { name: grip }).boundingBox())!;
  const to = (await page.getByRole("button", { name: onto }).boundingBox())!;
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(to.x + to.width / 2, to.y + 4, { steps: 12 });
  await page.mouse.up();
}

test("sections and store order can be dragged into place", async ({ browser }) => {
  const page = await phone(browser, cliPairCode(`Tester J ${run}`));
  const name = `Florist ${run}`;
  await page.goto("/#/settings");
  await page.getByRole("button", { name: /Shopping sections/ }).click();
  await page.getByPlaceholder("New section").fill(name);
  await page.getByRole("button", { name: "Add", exact: true }).first().click();

  // The new section is last; drag it to the top.
  const first = await page.getByRole("button", { name: /^Reorder / }).first().getAttribute("aria-label");
  await dragGrip(page, `Reorder ${name}`, first!);
  await expect(page.getByRole("button", { name: /^Reorder / }).first()).toHaveAccessibleName(`Reorder ${name}`);
  await expect
    .poll(async () => {
      const body = await (await page.request.get("/api/sync?since=0")).json();
      const live = body.changes.sections.filter((s: { deleted: boolean }) => !s.deleted);
      const min = Math.min(...live.map((s: { pos: number }) => s.pos));
      return live.find((s: { name: string }) => s.name === name)?.pos === min;
    })
    .toBe(true);

  // A store's own order: drag Florist from the bottom to the top there too.
  await page.getByRole("button", { name: /Stores/ }).click();
  await page.getByRole("button", { name: "Order", exact: true }).first().click();
  const store = (await page.getByRole("button", { name: /^Reorder .+ at / }).first().getAttribute("aria-label"))!.split(" at ")[1];
  const grips = page.getByRole("button", { name: new RegExp(`^Reorder .+ at ${store}$`) });
  const count = await grips.count();
  await grips.last().scrollIntoViewIfNeeded();
  const last = (await grips.last().getAttribute("aria-label"))!;
  const above = (await grips.nth(count - 4).getAttribute("aria-label"))!;
  await dragGrip(page, last, above);
  await expect(grips.nth(count - 4)).toHaveAccessibleName(last);

  // The keyboard works too: arrow down moves it back one place.
  await grips.nth(count - 4).press("ArrowDown");
  await expect(grips.nth(count - 3)).toHaveAccessibleName(last);
  await expect(grips.nth(count - 3)).toBeFocused();
});

test("delete asks once more, and anything else cancels the question", async ({ browser }) => {
  const page = await phone(browser, cliPairCode(`Tester K ${run}`));
  const name = `Kiosk ${run}`;
  await page.goto("/#/settings");
  await page.getByRole("button", { name: /Shopping sections/ }).click();
  await page.getByPlaceholder("New section").fill(name);
  await page.getByRole("button", { name: "Add", exact: true }).first().click();

  const row = page.locator("[data-reorder-row]", { has: page.getByRole("button", { name: `Reorder ${name}` }) });
  await row.getByRole("button", { name: "Delete section" }).click();
  await expect(row.getByText("Sure?")).toBeVisible();
  await page.getByRole("heading", { name: "Settings" }).click();
  await expect(row.getByText("Sure?")).toHaveCount(0);

  await row.getByRole("button", { name: "Delete section" }).click();
  await row.getByRole("button", { name: "Delete section" }).click();
  await expect(row).toHaveCount(0);
});

test("a new section can start hidden in every store", async ({ browser }) => {
  const page = await phone(browser, cliPairCode(`Tester L ${run}`));
  const name = `Garden ${run}`;
  await page.goto("/#/settings");
  await page.getByRole("button", { name: /Shopping sections/ }).click();
  const shown = page.getByRole("button", { name: "Show new section in stores" });
  await expect(shown).toHaveAttribute("aria-pressed", "true");
  await shown.click();
  await expect(shown).toHaveAttribute("aria-pressed", "false");
  await page.getByPlaceholder("New section").fill(name);
  await page.getByRole("button", { name: "Add", exact: true }).first().click();

  await page.getByRole("button", { name: /Stores/ }).click();
  await page.getByRole("button", { name: "Order", exact: true }).first().click();
  await expect(page.getByRole("button", { name: new RegExp(`^Show ${name} at `) })).toBeVisible();
});
