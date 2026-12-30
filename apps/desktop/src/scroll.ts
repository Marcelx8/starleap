// Where the conversation rests. It goes to your message when you send it, along
// with each new thing a running turn says or does, and to the answer when the
// turn is done. Text that's being written never moves line by line: the view
// takes one step when enough of it has gone below the edge.

/**
 * - end: keep to the bottom.
 * - reply: show the finished answer, from its first line if it's a long one.
 * - free: you scrolled away; leave the view alone.
 */
export type Hold = "end" | "reply" | "free";

/** Room left above a long answer's first line, px. */
const ABOVE = 16;

export interface Box {
  /** scrollTop now. */
  top: number;
  /** scrollHeight. */
  full: number;
  /** clientHeight. */
  view: number;
}

/** The scrollTop to rest at. `reply`: the answer's top inside the scrolled page. */
export function restAt(hold: Hold, box: Box, reply: number | null): number {
  const end = Math.max(0, box.full - box.view);
  if (hold === "free") return box.top;
  if (hold === "reply" && reply != null) return Math.max(0, Math.min(end, reply - ABOVE));
  return end;
}

/** What a scroll means. `set`: where the app itself last put the view. */
export function scrolled(hold: Hold, box: Box, set: number): Hold {
  const moved = box.top - set;
  const gap = box.full - box.view - box.top;
  if (Math.abs(moved) <= 2) return hold;
  if (moved < 0) {
    // The page got shorter and took the view with it: not you.
    if (gap < 2) return hold === "free" ? "end" : hold;
    return "free";
  }
  if (gap < 80) return "end";
  // Reading on through a long answer.
  return hold === "reply" ? "free" : hold;
}

/** What the turn is doing when the page grows. */
export interface Turn {
  active: boolean;
  /** You sent something and nothing has come back yet. */
  waiting: boolean;
  /** A reply is being written. */
  writing: boolean;
  /** How long ago the last new piece arrived, ms. */
  sincePiece: number;
}

/** Whether a page that grew moves the view. A new piece always does, unless you scrolled away. */
export function follows(turn: Turn, hold: Hold, box: Box): boolean {
  if (hold === "free") return false;
  if (!turn.active || turn.waiting) return true;
  const below = box.full - box.view - box.top;
  if (turn.writing) return below > box.view / 5;
  // A picture in a new piece, or the line that says how long it's been working.
  return turn.sincePiece < 2000 || below < 80;
}

/** How long the last thing said keeps its first line in view while steps pile up under it, ms. */
export function readFor(chars: number): number {
  return Math.min(30_000, 1500 + chars * 55);
}

/** Where a running turn takes the view: only ever down, and not past what's still being read. */
export function during(box: Box, said: number | null): number {
  return Math.max(box.top, restAt(said == null ? "end" : "reply", box, said));
}
