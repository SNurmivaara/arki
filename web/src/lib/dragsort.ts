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
