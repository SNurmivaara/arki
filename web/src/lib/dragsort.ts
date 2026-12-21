// Drag items between sections. Touch: hold ~350 ms, then drag. Mouse: just drag.
//
// Rows carry `data-drag-id`; drop zones carry `data-drop-section` (empty string
// means Unsorted). Anything inside `data-no-drag` (check buttons) is ignored.
import type { Attachment } from "svelte/attachments";

type Options = {
  ondrop: (itemId: string, sectionId: string | null) => void;
  ondragchange?: (dragging: boolean) => void;
};

const LONG_PRESS_MS = 350;
const SLOP_PX = 8;
const EDGE_PX = 90;

export function dragToSection(options: Options): Attachment<HTMLElement> {
  return (root) => {
    let row: HTMLElement | null = null;
    let ghost: HTMLElement | null = null;
    let target: HTMLElement | null = null;
    let pointerId = -1;
    let pointerType = "";
    let startX = 0;
    let startY = 0;
    let lastX = 0;
    let lastY = 0;
    let grabOffset = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let frame = 0;
    let dragging = false;

    function onDown(e: PointerEvent) {
      if (e.button !== 0 || row) return;
      const el = e.target as HTMLElement;
      if (el.closest("[data-no-drag]")) return;
      const r = el.closest<HTMLElement>("[data-drag-id]");
      if (!r || !root.contains(r)) return;
      row = r;
      pointerId = e.pointerId;
      pointerType = e.pointerType;
      startX = lastX = e.clientX;
      startY = lastY = e.clientY;
      if (pointerType !== "mouse") timer = setTimeout(begin, LONG_PRESS_MS);
    }

    function onMove(e: PointerEvent) {
      if (!row || e.pointerId !== pointerId) return;
      lastX = e.clientX;
      lastY = e.clientY;
      if (!dragging) {
        if (Math.hypot(lastX - startX, lastY - startY) > SLOP_PX) {
          // Mouse drags right away; a moving finger before the hold is a scroll.
          if (pointerType === "mouse") begin();
          else reset();
        }
        return;
      }
      track();
    }

    function begin() {
      clearTimeout(timer);
      if (!row) return;
      dragging = true;
      navigator.vibrate?.(12);
      const rect = row.getBoundingClientRect();
      grabOffset = startY - rect.top;
      ghost = row.cloneNode(true) as HTMLElement;
      ghost.classList.add("drag-ghost");
      Object.assign(ghost.style, { left: `${rect.left}px`, width: `${rect.width}px`, height: `${rect.height}px` });
      document.body.appendChild(ghost);
      row.classList.add("drag-source");
      document.documentElement.classList.add("dragging");
      options.ondragchange?.(true);
      track();
      frame = requestAnimationFrame(autoscroll);
    }

    function track() {
      if (!ghost) return;
      ghost.style.top = `${lastY - grabOffset}px`;
      const zone = document.elementFromPoint(lastX, lastY)?.closest<HTMLElement>("[data-drop-section]") ?? null;
      if (zone !== target) {
        target?.classList.remove("drop-target");
        target = zone;
        target?.classList.add("drop-target");
      }
    }

    function autoscroll() {
      if (!dragging) return;
      const bottomEdge = window.innerHeight - EDGE_PX - 64;
      const speed =
        lastY < EDGE_PX ? -Math.ceil((EDGE_PX - lastY) / 6) : lastY > bottomEdge ? Math.ceil((lastY - bottomEdge) / 6) : 0;
      if (speed) {
        window.scrollBy(0, speed);
        track();
      }
      frame = requestAnimationFrame(autoscroll);
    }

    function onUp(e: PointerEvent) {
      if (!row || e.pointerId !== pointerId) return;
      if (dragging) {
        const id = row.dataset.dragId!;
        const section = target?.dataset.dropSection;
        // The click that follows a drop must not open the item sheet.
        window.addEventListener("click", swallow, { capture: true, once: true });
        setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 400);
        reset();
        if (section !== undefined) options.ondrop(id, section === "" ? null : section);
        return;
      }
      reset();
    }

    function swallow(e: Event) {
      e.stopPropagation();
      e.preventDefault();
    }

    function reset() {
      clearTimeout(timer);
      cancelAnimationFrame(frame);
      const wasDragging = dragging;
      dragging = false;
      ghost?.remove();
      ghost = null;
      row?.classList.remove("drag-source");
      target?.classList.remove("drop-target");
      row = null;
      target = null;
      pointerId = -1;
      document.documentElement.classList.remove("dragging");
      if (wasDragging) options.ondragchange?.(false);
    }

    function onCancel(e: PointerEvent) {
      if (e.pointerId === pointerId) reset();
    }

    // Once a drag starts the page must not scroll under the finger. This needs a
    // non-passive touchmove listener; iOS ignores touch-action changes mid-gesture.
    function onTouchMove(e: TouchEvent) {
      if (dragging) e.preventDefault();
    }

    // Long-press would otherwise open the text callout / context menu.
    function onContextMenu(e: Event) {
      if (row) e.preventDefault();
    }

    root.addEventListener("pointerdown", onDown);
    root.addEventListener("contextmenu", onContextMenu);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    window.addEventListener("touchmove", onTouchMove, { passive: false });
    return () => {
      reset();
      root.removeEventListener("pointerdown", onDown);
      root.removeEventListener("contextmenu", onContextMenu);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("touchmove", onTouchMove);
    };
  };
}

// Reorder rows within one list by dragging a handle. The handle takes the
// gesture straight away (it has touch-action: none), so there's no long press.
//
// Rows carry `data-reorder-row`; the grip inside each carries `data-reorder-handle`.
// While dragging, the other rows slide aside to show where the row will land.
export function dragToReorder(ondrop: (from: number, to: number) => void): Attachment<HTMLElement> {
  return (root) => {
    let rows: HTMLElement[] = [];
    let source: HTMLElement | null = null;
    let ghost: HTMLElement | null = null;
    let pointerId = -1;
    let from = -1;
    let to = -1;
    let step = 0;
    let lastY = 0;
    let grabOffset = 0;
    let scrollStart = 0;
    let mids: number[] = [];
    let frame = 0;

    function onDown(e: PointerEvent) {
      if (e.button !== 0 || source) return;
      const handle = (e.target as HTMLElement).closest("[data-reorder-handle]");
      const row = handle?.closest<HTMLElement>("[data-reorder-row]");
      if (!row || !root.contains(row)) return;
      e.preventDefault();
      rows = [...root.querySelectorAll<HTMLElement>("[data-reorder-row]")];
      if (rows.length < 2) return;
      source = row;
      pointerId = e.pointerId;
      from = to = rows.indexOf(row);
      lastY = e.clientY;
      scrollStart = window.scrollY;
      const rect = row.getBoundingClientRect();
      step = rect.height;
      grabOffset = lastY - rect.top;
      // Midpoints in page coordinates, so autoscroll doesn't throw them off.
      mids = rows.map((r) => {
        const b = r.getBoundingClientRect();
        return b.top + b.height / 2 + scrollStart;
      });
      ghost = row.cloneNode(true) as HTMLElement;
      ghost.classList.add("drag-ghost");
      Object.assign(ghost.style, { left: `${rect.left}px`, width: `${rect.width}px`, height: `${rect.height}px` });
      document.body.appendChild(ghost);
      row.classList.add("reorder-source");
      root.classList.add("reordering");
      document.documentElement.classList.add("dragging");
      navigator.vibrate?.(12);
      track();
      frame = requestAnimationFrame(autoscroll);
    }

    function onMove(e: PointerEvent) {
      if (!source || e.pointerId !== pointerId) return;
      lastY = e.clientY;
      track();
    }

    function track() {
      if (!ghost) return;
      ghost.style.top = `${lastY - grabOffset}px`;
      // Where the dragged row's centre sits among the others' centres.
      const centre = lastY - grabOffset + step / 2 + window.scrollY;
      let index = 0;
      for (let i = 0; i < rows.length; i++) if (i !== from && mids[i] < centre) index++;
      if (index === to) return;
      to = index;
      rows.forEach((r, i) => {
        const shift = i > from && i <= to ? -step : i < from && i >= to ? step : 0;
        r.style.transform = i === from ? `translateY(${(to - from) * step}px)` : shift ? `translateY(${shift}px)` : "";
      });
    }

    function autoscroll() {
      if (!source) return;
      const bottomEdge = window.innerHeight - EDGE_PX - 64;
      const speed =
        lastY < EDGE_PX ? -Math.ceil((EDGE_PX - lastY) / 6) : lastY > bottomEdge ? Math.ceil((lastY - bottomEdge) / 6) : 0;
      if (speed) {
        window.scrollBy(0, speed);
        track();
      }
      frame = requestAnimationFrame(autoscroll);
    }

    function onUp(e: PointerEvent) {
      if (!source || e.pointerId !== pointerId) return;
      const [a, b] = [from, to];
      reset();
      if (a !== b) ondrop(a, b);
    }

    function onCancel(e: PointerEvent) {
      if (e.pointerId === pointerId) reset();
    }

    function reset() {
      cancelAnimationFrame(frame);
      ghost?.remove();
      ghost = null;
      for (const r of rows) r.style.transform = "";
      source?.classList.remove("reorder-source");
      root.classList.remove("reordering");
      document.documentElement.classList.remove("dragging");
      source = null;
      rows = [];
      pointerId = -1;
    }

    function onTouchMove(e: TouchEvent) {
      if (source) e.preventDefault();
    }

    root.addEventListener("pointerdown", onDown);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    window.addEventListener("touchmove", onTouchMove, { passive: false });
    return () => {
      reset();
      root.removeEventListener("pointerdown", onDown);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("touchmove", onTouchMove);
    };
  };
}

/** Move one entry of a list, as the reorder drag reports it. */
export function moved<T>(list: T[], from: number, to: number): T[] {
  const next = [...list];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}
