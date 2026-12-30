import type { StudioAt } from "./state.ts";
import { kindOf } from "./studio.ts";

/** What the count in Settings covers: the main parts, then the extras. The same names as in `usage.rs`. */
export type Part = "main" | "sessions" | "studio" | "methods" | "screen" | "voice" | "threeD" | "comfy" | "design" | "phone" | "beats";
export interface Count {
  opened: number;
  used: number;
}
/** By day, numbered from 1 January 1970. */
export type Days = Record<number, Partial<Record<Part, Count>>>;

/** `how`: what counts as really using it. `opens`: there's something to open, apart from using it. */
export const PARTS: { id: Part; name: string; opens: boolean; how: string }[] = [
  { id: "main", name: "Main session", opens: false, how: "a message to it" },
  { id: "sessions", name: "Other sessions", opens: false, how: "a message to one, or a quick question" },
  { id: "studio", name: "Studio", opens: true, how: "a click or a key in what it shows" },
  { id: "methods", name: "Methods", opens: true, how: "a run" },
  { id: "screen", name: "Screen control", opens: true, how: "a look at a window, or a task in one" },
  { id: "voice", name: "Voice", opens: false, how: "something you said, or a reply read aloud" },
  { id: "threeD", name: "3D", opens: true, how: "a click or a key in a model, or something built" },
  { id: "comfy", name: "ComfyUI", opens: true, how: "a run" },
  { id: "design", name: "Design view", opens: true, how: "a click or a key in it, or the main session reading it" },
  { id: "phone", name: "Phone page", opens: true, how: "a message, an answer or a stop from it" },
  { id: "beats", name: "Beats", opens: true, how: "a click or a key in one" },
];

/** The part of its own that something in the Studio belongs to, if any. */
export function partOf(at: StudioAt): Part | null {
  if (at.tab === "design") return "design";
  const file = at.tab === "files" ? (at.takes?.files[0] ?? at.file) : null;
  switch (file && kindOf(file.path)) {
    case "model":
    case "scene":
    case "character":
      return "threeD";
    case "beat":
      return "beats";
    case "flow":
      return "comfy";
    default:
      return null;
  }
}

/** A row for each part: its count on each of the last days, oldest first, and both added up. */
export function rows(days: Days, today: number, span = 14) {
  return PARTS.map((p) => {
    const cells = Array.from({ length: span }, (_, i) => days[today - span + 1 + i]?.[p.id] ?? null);
    const sum = (k: keyof Count) => cells.reduce((n, c) => n + (c?.[k] ?? 0), 0);
    return { ...p, cells, opened: sum("opened"), used: sum("used") };
  });
}
