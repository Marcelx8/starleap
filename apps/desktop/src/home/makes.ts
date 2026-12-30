// What the home screen and an empty chat offer to make, and what "Carry on"
// shows. No drawing and no calls here, so it can be tested on its own.
import type { Creation, Live, Task } from "../api.ts";

export type Start =
  /** A whole sentence in the message box, with the part to change picked out. Nothing is sent. */
  | { do: "say"; text: string; change: string }
  /** The 3D window, open on this builder. */
  | { do: "build"; pick: "character" | "scene" }
  /** A workflow for your own ComfyUI. */
  | { do: "recipe"; id: string }
  /** A session in a folder you choose. */
  | { do: "folder" };

export interface Make {
  id: string;
  /** Answers "What do you want to make?". */
  label: string;
  hint: string;
  /** Where it goes, inside the folder for new things. */
  folder: string;
  start: Start;
}
export interface Group {
  id: "sound" | "3d" | "pictures" | "pages" | "code";
  name: string;
  line: string;
  makes: Make[];
}

const say = (before: string, change: string, after = ""): Start => ({ do: "say", text: `${before}${change}${after}`, change });

export const GROUPS: Group[] = [
  {
    id: "sound",
    name: "Sound",
    line: "Beats you hear, see and change note by note.",
    makes: [
      { id: "beat", label: "A beat", hint: "Describe it, then play it and change any note", folder: "Beats", start: say("Make me a beat: ", "slow and warm, around 90 bpm, with soft keys") },
      { id: "song", label: "A song", hint: "Sung, from a style and your lyrics, through ComfyUI", folder: "Songs", start: { do: "recipe", id: "song" } },
    ],
  },
  {
    id: "3d",
    name: "3D",
    line: "Figures and things you can turn, pose and export.",
    makes: [
      { id: "character", label: "A character", hint: "A person with bones, clothes and moves", folder: "3D", start: { do: "build", pick: "character" } },
      { id: "scene", label: "An object or scene", hint: "Props, animals, robots and small scenes", folder: "3D", start: { do: "build", pick: "scene" } },
      { id: "photo-3d", label: "Photo to 3D", hint: "One clear photo becomes a model, through ComfyUI", folder: "3D", start: { do: "recipe", id: "photo-3d" } },
    ],
  },
  {
    id: "pictures",
    name: "Pictures",
    line: "Logos and drawings, or painted from your words.",
    makes: [
      { id: "drawing", label: "A drawing or logo", hint: "Drawn as an SVG, sharp at any size", folder: "Pictures", start: say("Draw me a logo as an SVG: ", "a fox curled around a star, in two colors") },
      { id: "picture", label: "A picture", hint: "Painted from your words, through ComfyUI", folder: "Pictures", start: { do: "recipe", id: "picture-fast" } },
      { id: "change-picture", label: "Photo edit", hint: "Say what should change in it, through ComfyUI", folder: "Pictures", start: { do: "recipe", id: "change-picture" } },
    ],
  },
  {
    id: "pages",
    name: "Pages and apps",
    line: "They open right here while they're being made.",
    makes: [
      { id: "page", label: "A page", hint: "One page you can open, share or print", folder: "Pages", start: say("Make me a page: ", "a small coffee shop with its menu and opening hours") },
      { id: "app", label: "An app", hint: "Something small that works, in a folder of its own", folder: "Apps", start: say("Make me a small app in its own new folder: ", "a habit tracker that shows my streaks", ". Show it to me when it runs.") },
    ],
  },
  {
    id: "code",
    name: "Code",
    line: "In your own project, asking before it changes things.",
    makes: [{ id: "folder", label: "Work in a folder", hint: "Choose the folder and the agent", folder: "", start: { do: "folder" } }],
  },
];
export const MAKES = GROUPS.flatMap((g) => g.makes);

/** What has to be there before this one can start, in a few words. */
export function needs(m: Make, have: { comfy: boolean | null; local: boolean }): { note: string; stop: boolean } | null {
  // The workflow opens without it too, and says how to get it.
  if (m.start.do === "recipe" && have.comfy === false) return { note: "needs ComfyUI", stop: false };
  // A local model has no tools here, so it can't make a file.
  if (m.start.do === "say" && have.local) return { note: "needs Claude", stop: true };
  return null;
}

/** Where the part to change sits in a starter's sentence. */
export function changeAt(m: Make): [number, number] | null {
  if (m.start.do !== "say") return null;
  const at = m.start.text.indexOf(m.start.change);
  return [at, at + m.start.change.length];
}
/** Words a starter put there and nobody touched. */
export const isStarter = (text: string) => MAKES.some((m) => m.start.do === "say" && m.start.text === text.trim());

/** A session something was said or done in. */
export const isUsed = (t: Task) => !!(t.started || t.sessionId || t.lastResult);

/**
 * What "Carry on" shows: the session you had open last, then the ones waiting
 * on you, then the latest. Empty for someone who hasn't used the app yet.
 */
export function carryOn(tasks: Task[], live: Record<string, Live | undefined>, last: string | null, most = 3): Task[] {
  const used = tasks.filter((t) => !t.archived && isUsed(t));
  const waits = (t: Task) => (live[t.id]?.state === "waiting" ? 1 : 0);
  return used
    .sort((a, b) => Number(b.id === last) - Number(a.id === last) || waits(b) - waits(a) || b.updatedAt - a.updatedAt)
    .slice(0, most);
}

const inside = (cwd: string, base: string) => {
  const flat = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
  return !!base && `${flat(cwd)}/`.startsWith(`${flat(base)}/`);
};
const ALWAYS = ["beat", "character", "scene"];
const SOMETIMES = ["model", "page", "image", "video", "audio"];
/**
 * What sessions made last. A project's own pictures and pages aren't news:
 * outside the folder for new things only what changed since the session began
 * counts, and no session fills the row.
 */
export function madeLast(files: Creation[], tasks: Record<string, Task>, base: string, most = 6, each = 3): Creation[] {
  const from = new Map<string, number>();
  const seen = new Set<string>();
  return [...files]
    .sort((a, b) => b.modified - a.modified)
    .filter((c) => {
      const t = c.taskId ? tasks[c.taskId] : undefined;
      if (!t || t.archived) return false;
      const ok = ALWAYS.includes(c.kind) || (SOMETIMES.includes(c.kind) && (inside(t.cwd, base) || c.modified >= t.createdAt));
      const n = from.get(t.id) ?? 0;
      const id = `${t.cwd}\n${c.path}`;
      if (!ok || n >= each || seen.has(id)) return false;
      seen.add(id);
      from.set(t.id, n + 1);
      return true;
    })
    .slice(0, most);
}

/** The first bar of the sample beat's chorus, as it stands before you press Play. */
export const SAMPLE_ROWS: [string, string][] = [
  ["Melody", "x-.xx-.xx--.x-x-"],
  ["Bass", "x--.x.x-x-..x-x-"],
  ["Open hat", "..x...x...x...x."],
  ["Hats", "xxxxxxxxxxxxxxxx"],
  ["Snare", "....x.......x..."],
  ["Kick", "x.....x.x..x...."],
];
/** A made thing's name without what only the computer needs: "rainy-night.beat.json" is "rainy-night". */
export const plainName = (name: string) => name.replace(/\.(beat|scene|character)\.json$|(?<=.)\.[a-z0-9]{1,5}$/i, "");

/** One bar of a beat's part in the same shape: x is a note, - is it ringing on. */
export function barOf(lines: Record<string, { at: number; long: number }[] | undefined>, track: string, bar: number): string {
  return Array.from({ length: 16 }, (_, i) => {
    const at = bar * 16 + i;
    const n = lines[track]?.find((k) => k.at <= at && at < k.at + k.long);
    return n ? (n.at === at ? "x" : "-") : ".";
  }).join("");
}
