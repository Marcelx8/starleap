// What a new chat starts with, and choosing what it goes without.
import assert from "node:assert/strict";
import { test } from "node:test";
import { beganAt } from "../src/context.ts";
import { biggest, choices, partName, size } from "../src/start.ts";

const start = { kind: "start", tokens: 52_000, parts: [{ kind: "claude", tokens: 18_000 }] };

test("the count belongs to the conversation as it is now", () => {
  assert.equal(beganAt([start, { kind: "assistant" }]).tokens, 52_000);
  assert.equal(beganAt([start, { kind: "carry" }]), null, "a fresh session, not counted yet");
  assert.equal(beganAt([start, { kind: "carry" }, { ...start, tokens: 53_000 }]).tokens, 53_000);
  assert.equal(beganAt([start, { kind: "notice", reset: true }]), null);
  assert.equal(beganAt([]), null);
});

test("the biggest parts are named and the rest is counted together", () => {
  const parts = [1, 2, 3, 4, 5].map((n) => ({ kind: "server", name: `s${n}`, tokens: n * 100 }));
  const b = biggest(parts, 3);
  assert.deepEqual([b.shown.map((p) => p.name), b.others, b.tokens], [["s5", "s4", "s3"], 2, 300]);
  assert.equal(biggest(parts, 4).others, 0, "one more is named, not counted");
});

test("a choice stays on the list, with its size, while it's left out", () => {
  const latest = {
    at: 1,
    tokens: 52_000,
    parts: [{ kind: "claude", tokens: 18_000 }, { kind: "server", name: "claude.ai Mail", tokens: 500, key: "server:claude.ai Mail" }],
    out: [{ kind: "plugin", name: "slides", tokens: 8_000, key: "plugin:slides@home" }],
  };
  assert.deepEqual(choices(latest, ["plugin:slides@home", "plugin:new@home"]), [
    { key: "plugin:slides@home", name: "slides plugin", tokens: 8_000, on: false },
    { key: "server:claude.ai Mail", name: "Mail", tokens: 500, on: true },
    { key: "plugin:new@home", name: "new plugin", tokens: null, on: false },
  ]);
  assert.deepEqual(choices(null, []), []);
  // Turned back on, before the next chat counted it again.
  assert.equal(choices(latest, [])[0].on, true);
});

test("names and sizes read plainly", () => {
  assert.equal(partName({ kind: "claude" }), "Claude Code itself");
  assert.deepEqual([52_400, 9_960, 1_949, 960, 634].map(size), ["52k", "10k", "1.9k", "1.0k", "630"]);
});
