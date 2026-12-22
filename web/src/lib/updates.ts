// Gets a new release onto screens. The service worker serves the app shell from
// its cache, so a page keeps running the old code until a new sw.js has taken
// over and the page reloads. A home-screen app is resumed rather than reloaded,
// so without this it can stay on an old release for days.
//
// - Look for a new sw.js on launch, whenever the app comes back to the front,
//   and as soon as the server reports a build other than this page's.
// - Once a new release is ready, reload at once if the page hasn't been touched
//   since it came to the front, otherwise at the next tab change or when the
//   app goes away, so nothing half-typed is lost.

declare const __ARKI_BUILD__: string;

/** This page's build. The server sends its own in X-Arki-Build. */
export const BUILD = __ARKI_BUILD__;

// The dev server has no service worker and its build never matches the server's.
const enabled = import.meta.env.PROD && typeof window !== "undefined";

const RELOADED_FOR = "arki-reloaded-for";

let touched = false;
let reloadPending = false;
let seenServerBuild = BUILD;

function reloadSoon(): void {
  if (document.hidden || !touched) location.reload();
  else reloadPending = true;
}

function checkForUpdate(): void {
  void navigator.serviceWorker
    ?.getRegistration()
    .then((r) => r?.update())
    .catch(() => undefined);
}

/** Called with the X-Arki-Build of every server response. */
export function noteServerBuild(build: string | null): void {
  if (!enabled || !build || build === seenServerBuild) return;
  seenServerBuild = build;
  if (build === BUILD) return;
  // With a service worker, a reload would only bring back the cached shell:
  // fetch the new worker first, and its takeover reloads the page.
  if (navigator.serviceWorker?.controller) {
    checkForUpdate();
  } else if (sessionStorage.getItem(RELOADED_FOR) !== build) {
    // Once per server build: if a reload doesn't bring it (a caching proxy, say),
    // carry on with this one rather than reload forever.
    sessionStorage.setItem(RELOADED_FOR, build);
    reloadSoon();
  }
}

export function keepUpToDate(): void {
  if (!enabled) return;

  const markTouched = () => {
    touched = true;
  };
  addEventListener("pointerdown", markTouched, { capture: true, passive: true });
  addEventListener("keydown", markTouched, { capture: true, passive: true });

  // A tab change is the "next navigation": nothing is being typed.
  addEventListener("hashchange", () => {
    if (reloadPending) location.reload();
  });
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) {
      if (reloadPending) location.reload();
      return;
    }
    touched = false;
    checkForUpdate();
  });

  if (!("serviceWorker" in navigator)) return;
  const sw = navigator.serviceWorker;
  // With no controller this is the first install: nothing on screen is stale.
  const hadController = sw.controller !== null;
  sw.addEventListener("controllerchange", () => {
    if (hadController) reloadSoon();
  });
  sw.register("/sw.js", { scope: "/" }).catch(() => undefined);
}
