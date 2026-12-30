// What the phone page and the computer say to each other. The other end is
// phone.rs. No React and nothing of the page in here, so it can be tested.
import type { Risk } from "../api";

export type Part = { label: string; text: string; kind: "say" | "text" | "code" | "old" | "new" };

export type Card = {
  task: string;
  request: string;
  session: string;
  folder: string;
  title: string;
  risk: Risk;
  parts: Part[];
  /** Can't be undone: say yes twice. */
  sure: boolean;
  /** Why this can only be allowed on the computer. */
  here: string | null;
  digest: string;
};

export type Session = { id: string; name: string; state: string; activity: string | null; error: string | null; updated: number };

export type Line =
  | { k: "you"; ts: number; text: string; phone: boolean; images: number }
  | { k: "it"; ts: number; text: string }
  | { k: "did"; ts: number; n: number; text: string }
  | { k: "update"; ts: number; name: string; text: string }
  | { k: "note"; ts: number; text: string };

export type News = {
  v: number;
  l: number;
  app: { name: string; theme: string; palette: string };
  main: Session | null;
  others: Session[];
  asks: Card[];
  /** What waits but can only be done on the computer. */
  here: string[];
  strict: boolean;
  writing?: string;
  log?: Line[];
};

/** Why there's no news: this phone isn't connected, Tailscale there is signed in
 *  as someone else, the app isn't answering
 *  behind the address, or the address itself can't be reached. */
export type Lost = "stranger" | "login" | "closed" | "away";

export class NoLink extends Error {
  readonly why: Lost;
  constructor(why: Lost) {
    super(why);
    this.why = why;
  }
}

/** The code in the address a QR code opened, if it holds one. */
export function codeIn(hash: string): string | null {
  const m = /^#pair=([0-9A-Za-z-]{8,12})$/.exec(hash);
  return m ? m[1] : null;
}

/** What to call this phone until it's given a name. */
export function phoneName(agent: string): string {
  if (/iPhone/.test(agent)) return "iPhone";
  if (/iPad/.test(agent)) return "iPad";
  if (/Android/.test(agent)) return "Android phone";
  return "My phone";
}

/** News on top of what was there: the conversation only comes when it changed. */
export function joined(old: News | null, next: News): News {
  return next.log ? next : { ...next, log: old?.log };
}

/** How long to wait before trying again, a little longer each time. */
export const pause = (tries: number) => Math.min(1000 * 2 ** Math.max(0, tries - 1), 15_000);

/** A message sent from here that the computer hasn't shown yet. `before` is
 *  how many times the conversation held these words already. */
export type Sent = { id: string; text: string; before: number; failed?: string };

const times = (log: Line[], text: string) => log.filter((l) => l.k === "you" && l.phone && l.text === text).length;

/** One more message on its way. */
export function sending(sent: Sent[], log: Line[], id: string, text: string): Sent[] {
  const rest = sent.filter((s) => s.id !== id);
  return [...rest, { id, text, before: times(log, text) + rest.filter((s) => s.text === text && !s.failed).length }];
}

/** Drop the ones that are in the conversation now. */
export function stillSending(sent: Sent[], log: Line[]): Sent[] {
  const left = sent.filter((s) => s.failed || times(log, s.text) <= s.before);
  return left.length === sent.length ? sent : left;
}

// Only a clear "I don't know this phone" makes it forget its key.
const status = (code: number): Lost => (code === 401 ? "stranger" : code === 403 ? "login" : "closed");

/** The calls. `key` is what this phone got when it was connected. */
export function link(key: string, get: typeof fetch = fetch.bind(globalThis)) {
  const post = async (path: string, body: unknown): Promise<any> => {
    let r: Response;
    try {
      r = await get(`/api/${path}`, {
        method: "POST",
        headers: { "Content-Type": "application/json", ...(key ? { Authorization: `Bearer ${key}` } : {}) },
        body: JSON.stringify(body),
        cache: "no-store",
      });
    } catch {
      throw new NoLink("away");
    }
    const out = await r.json().catch(() => null);
    if (r.ok && out) return out;
    // A reason in words is the app's own answer; anything else came from
    // something between here and there.
    if (typeof out?.error === "string" && out.error && r.status !== 401) throw new Error(out.error);
    throw new NoLink(status(r.status));
  };
  return {
    now: async (v: number, l: number, signal?: AbortSignal): Promise<News> => {
      let r: Response;
      try {
        r = await get(`/api/now?v=${v}&l=${l}`, { headers: { Authorization: `Bearer ${key}` }, cache: "no-store", signal });
      } catch (e) {
        if (signal?.aborted) throw e;
        throw new NoLink("away");
      }
      if (!r.ok) throw new NoLink(status(r.status));
      return r.json().catch(() => {
        throw new NoLink("closed");
      });
    },
    pair: async (code: string, name: string): Promise<string> => (await post("pair", { code, name })).key,
    send: (id: string, text: string) => post("send", { id, text }),
    answer: (c: Card, yes: boolean, sure: boolean, why = "") =>
      post("answer", { task: c.task, request: c.request, digest: c.digest, yes, sure, why }),
    stop: (task?: string) => post("stop", task ? { task } : {}),
  };
}

export type Link = ReturnType<typeof link>;
