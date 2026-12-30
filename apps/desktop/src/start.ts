// What a new Claude chat carried before the first word, and what the user
// chose to leave out of the next ones.
import type { Start, StartPart } from "./api";
import { APP } from "./name.ts";

const NAMES: Record<string, string> = {
  claude: "Claude Code itself",
  app: APP,
  skills: "Your own skills",
  agents: "Your own agents",
  memory: "CLAUDE.md files",
  hooks: "Other start hooks",
  rest: "Your message and the rest",
};

export function partName(p: Pick<StartPart, "kind" | "name">): string {
  if (p.kind === "plugin") return `${p.name} plugin`;
  if (p.kind === "server") return (p.name ?? "").replace(/^claude\.ai /, "");
  return NAMES[p.kind] ?? p.kind;
}

/** The biggest few by name, and the others counted together. */
export function biggest(parts: StartPart[], n = 8): { shown: StartPart[]; others: number; tokens: number } {
  const sorted = [...parts].sort((a, b) => b.tokens - a.tokens);
  // One left over is as short to name as to count.
  const cut = sorted.length <= n + 1 ? sorted.length : n;
  const rest = sorted.slice(cut);
  return { shown: sorted.slice(0, cut), others: rest.length, tokens: rest.reduce((t, p) => t + p.tokens, 0) };
}

export interface Choice {
  key: string;
  name: string;
  /** Its share of a start, or null when it was never counted. */
  tokens: number | null;
  on: boolean;
}

/** What new chats can go without: what the latest one loaded, and what's left out. */
export function choices(start: Start | null, leaveOut: string[]): Choice[] {
  const found = new Map<string, Choice>();
  for (const p of [...(start?.parts ?? []), ...(start?.out ?? [])]) {
    if (p.key && !found.has(p.key)) found.set(p.key, { key: p.key, name: partName(p), tokens: p.tokens, on: true });
  }
  for (const key of leaveOut) {
    const known = found.get(key);
    if (known) known.on = false;
    else {
      const [, kind, id] = key.match(/^(plugin|server):(.*)$/) ?? [, "", key];
      found.set(key, { key, name: partName({ kind: kind || key, name: kind === "plugin" ? id.split("@")[0] : id }), tokens: null, on: false });
    }
  }
  return [...found.values()].sort((a, b) => (b.tokens ?? 0) - (a.tokens ?? 0) || a.name.localeCompare(b.name));
}

/** Small parts keep a decimal, so they don't all read 1k or 0k. */
export function size(n: number): string {
  return n >= 9950 ? `${Math.round(n / 1000)}k` : n >= 950 ? `${(n / 1000).toFixed(1)}k` : String(Math.round(n / 10) * 10);
}
