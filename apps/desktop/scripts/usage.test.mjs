import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { PARTS, partOf, rows } from "../src/usage.ts";

const file = (path) => ({ tab: "files", file: { taskId: "t", path, name: path } });

test("what the Studio shows belongs to a part of its own, or just to the Studio", () => {
  assert.equal(partOf(file("a/rocket.glb")), "threeD");
  assert.equal(partOf(file("town.scene.json")), "threeD");
  assert.equal(partOf(file("fox.character.json")), "threeD");
  assert.equal(partOf(file("groove.beat.json")), "beats");
  assert.equal(partOf(file("photo.comfy.json")), "comfy");
  assert.equal(partOf(file("index.html")), null);
  assert.equal(partOf({ tab: "files" }), null);
  assert.equal(partOf({ tab: "files", takes: { title: "x", files: [{ taskId: "t", path: "a.beat.json", name: "a" }] } }), "beats");
});

test("a tab beside the files goes by the tab, whatever file is still open behind it", () => {
  assert.equal(partOf({ ...file("groove.beat.json"), tab: "design" }), "design");
  assert.equal(partOf({ ...file("groove.beat.json"), tab: "changes" }), null);
});

test("the table has every part, unused ones too, with the last two weeks in order", () => {
  const all = rows({ 100: { beats: { opened: 2, used: 0 } }, 99: { beats: { opened: 0, used: 3 } }, 80: { beats: { opened: 5, used: 5 } } }, 100);
  assert.deepEqual(all.map((r) => r.id), PARTS.map((p) => p.id));
  const beats = all.find((r) => r.id === "beats");
  assert.equal(beats.cells.length, 14);
  assert.deepEqual(beats.cells.at(-1), { opened: 2, used: 0 });
  assert.deepEqual(beats.cells.at(-2), { opened: 0, used: 3 });
  // Totals are of the days shown.
  assert.deepEqual([beats.opened, beats.used], [2, 3]);
  const phone = all.find((r) => r.id === "phone");
  assert.deepEqual([phone.opened, phone.used, phone.cells.every((c) => c === null)], [0, 0, true]);
});

test("the backend counts the same parts under the same names", () => {
  const src = readFileSync(new URL("../src-tauri/src/usage.rs", import.meta.url), "utf8");
  const names = src.match(/pub enum Part \{([^}]+)\}/)[1].split(",").map((s) => s.trim()).filter(Boolean);
  assert.deepEqual(names.map((n) => n[0].toLowerCase() + n.slice(1)), PARTS.map((p) => p.id));
});
