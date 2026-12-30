import { useEffect, useRef, type KeyboardEvent, type PointerEvent } from "react";
import { api } from "../../api";
import { useApp, type StudioAt } from "../../state";
import { partOf } from "../../usage";

/**
 * Counts what the Studio shows: opened when you put it there, not when a
 * session did, and used at the first click or key in each thing. Goes on the
 * element around what's shown.
 */
export function useCounted(taskId: string, at: StudioAt) {
  const auto = useApp((s) => s.studio.auto);
  const part = partOf(at);
  const shown = [taskId, at.tab, at.takes?.title ?? at.snippet?.title ?? at.file?.path].join(" ");
  const box = useRef<HTMLDivElement>(null);
  const counted = useRef("");
  const use = () => {
    if (counted.current === shown) return;
    counted.current = shown;
    api.usage("studio", "used");
    // ComfyUI counts its runs.
    if (part && part !== "comfy") api.usage(part, "used");
  };

  useEffect(() => {
    if (!auto) api.usage("studio", "opened");
  }, []);
  useEffect(() => {
    if (part && !auto) api.usage(part, "opened");
  }, [shown]);
  // A page or a dev server is a frame, which keeps its clicks to itself: it only takes the focus.
  useEffect(() => {
    const f = () => {
      const at = document.activeElement;
      if (at?.tagName === "IFRAME" && box.current?.contains(at)) use();
    };
    window.addEventListener("blur", f);
    return () => window.removeEventListener("blur", f);
  });

  return {
    ref: box,
    onPointerDownCapture: (e: PointerEvent) => {
      if (!(e.target as Element).closest('[aria-label="Back to the files"]')) use();
    },
    onKeyDownCapture: (e: KeyboardEvent) => {
      if (e.key !== "Escape" && !e.ctrlKey && !e.metaKey) use();
    },
  };
}
