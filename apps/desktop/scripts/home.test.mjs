import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { readBeat } from "../src/beat/beat.ts";
import { RECIPES } from "../src/comfy/recipes.ts";
import { nothingSaid } from "../src/session.ts";
import { barOf, carryOn, changeAt, GROUPS, isStarter, madeLast, MAKES, needs, plainName, SAMPLE_ROWS } from "../src/home/makes.ts";

const task = (id, over = {}) => ({ id, name: id, cwd: `/work/${id}`, archived: false, started: true, createdAt: 0, updatedAt: 1, ...over });
const file = (taskId, path, over = {}) => ({ taskId, path, name: path, kind: "page", modified: 10, ...over });

test("every kind of thing is on the shelf, and each can be started", () => {
  assert.deepEqual(GROUPS.map((g) => g.id), ["sound", "3d", "pictures", "pages", "code"]);
  assert.equal(new Set(MAKES.map((m) => m.id)).size, MAKES.length);
  for (const m of MAKES) {
    if (m.start.do === "recipe") assert.ok(RECIPES.some((r) => r.id === m.start.id), `${m.id}: no workflow ${m.start.id}`);
    if (m.start.do !== "folder") assert.match(m.folder, /^[A-Za-z0-9]+$/);
  }
});

test("a starter picks out the part to change, and counts as untouched until you change it", () => {
  for (const m of MAKES.filter((m) => m.start.do === "say")) {
    const [from, to] = changeAt(m);
    assert.equal(m.start.text.slice(from, to), m.start.change);
    assert.ok(isStarter(` ${m.start.text}\n`));
    assert.ok(!isStarter(`${m.start.text} faster`));
  }
  assert.equal(changeAt(MAKES.find((m) => m.id === "character")), null);
  assert.ok(!isStarter(""));
});

test("each start says what's missing", () => {
  const by = (id) => MAKES.find((m) => m.id === id);
  const here = { comfy: true, local: false };
  for (const m of MAKES) assert.equal(needs(m, here), null);
  assert.equal(needs(by("song"), { ...here, comfy: false }).stop, false, "it opens and says how to get ComfyUI");
  assert.equal(needs(by("song"), { ...here, comfy: null }), null, "not known yet");
  assert.equal(needs(by("beat"), { ...here, local: true }).stop, true);
  assert.equal(needs(by("character"), { comfy: false, local: true }), null, "the 3D builder needs neither");
});

test("carry on: the one you had open, then the ones waiting on you, then the latest", () => {
  const tasks = [task("old", { updatedAt: 1 }), task("new", { updatedAt: 9 }), task("asks", { updatedAt: 2 }), task("open", { updatedAt: 3 }), task("gone", { updatedAt: 99, archived: true })];
  const live = { asks: { state: "waiting" } };
  assert.deepEqual(carryOn(tasks, live, "open").map((t) => t.id), ["open", "asks", "new"]);
  assert.deepEqual(carryOn(tasks, live, null).map((t) => t.id), ["asks", "new", "open"]);
  // A session nothing was said in is nothing to carry on with: that's a new user.
  assert.deepEqual(carryOn([task("empty", { started: false })], {}, "empty"), []);
});

test("made last: what sessions made, not what a project already had", () => {
  const tasks = {
    beats: task("beats", { cwd: "C:\\Docs\\Starleap\\Beats", createdAt: 50 }),
    shop: task("shop", { cwd: "/work/shop", createdAt: 50 }),
    away: task("away", { archived: true }),
  };
  const made = madeLast(
    [
      file("shop", "old.html", { modified: 40 }),
      file("shop", "new.html", { modified: 60 }),
      file("shop", "notes.md", { kind: "doc", modified: 90 }),
      file("beats", "cover.svg", { kind: "image", modified: 20 }),
      file("beats", "a.beat.json", { kind: "beat", modified: 70 }),
      file("beats", "a.beat.json", { kind: "beat", modified: 70 }),
      file("away", "x.beat.json", { kind: "beat", modified: 99 }),
    ],
    tasks,
    "c:/docs/starleap/",
  );
  assert.deepEqual(made.map((c) => c.path), ["a.beat.json", "new.html", "cover.svg"]);
  const many = Array.from({ length: 9 }, (_, i) => file("beats", `${i}.beat.json`, { kind: "beat", modified: i }));
  assert.equal(madeLast(many, tasks, "").length, 3, "no session fills the row");
});

test("a made thing goes by its plain name", () => {
  assert.deepEqual(["rainy-night.beat.json", "pip.character.json", "cafe.html", "v1.2 cover.png", ".env", "LICENSE"].map(plainName), ["rainy-night", "pip", "cafe", "v1.2 cover", ".env", "LICENSE"]);
});

test("the picture of the sample beat is the beat it plays", () => {
  const { beat } = readBeat(readFileSync(new URL("./samples/night-drive.beat.json", import.meta.url), "utf8"));
  const { lines } = beat.parts.find((p) => p.name === "chorus");
  for (const [name, row] of SAMPLE_ROWS) assert.equal(barOf(lines, name, 0), row, name);
});

test("a chat is empty until something was said, also once Claude started in it", () => {
  assert.ok(nothingSaid([]));
  assert.ok(nothingSaid([{ kind: "session_start", resume: null }, { kind: "init" }, { kind: "session_end", code: 0 }]));
  assert.ok(!nothingSaid([{ kind: "session_start", resume: "abc" }]), "a saved conversation");
  assert.ok(!nothingSaid([{ kind: "session_start", resume: null }, { kind: "prompt" }]));
  assert.ok(!nothingSaid([{ kind: "session_start", resume: null }, { kind: "session_end", code: 1 }]), "it says why it ended");
});
