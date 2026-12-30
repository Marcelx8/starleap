import assert from "node:assert/strict";
import { test } from "node:test";
import { during, follows, readFor, restAt, scrolled } from "../src/scroll.ts";

const box = (top, full = 2000, view = 500) => ({ top, full, view });

test("a sent message and a short answer rest at the bottom", () => {
  assert.equal(restAt("end", box(0), null), 1500);
  assert.equal(restAt("reply", box(0), 1800), 1500);
  assert.equal(restAt("reply", box(0), null), 1500);
  assert.equal(restAt("end", box(0, 300), null), 0);
});

test("a long answer rests on its first line", () => {
  assert.equal(restAt("reply", box(0), 900), 884);
  assert.equal(restAt("reply", box(0), 5), 0);
});

test("scrolling up stops the app moving the view, and the bottom takes it back", () => {
  assert.equal(scrolled("end", box(1200), 1500), "free");
  assert.equal(restAt("free", box(1200), 900), 1200);
  assert.equal(scrolled("free", box(1300), 1200), "free");
  assert.equal(scrolled("free", box(1450), 1200), "end");
});

test("the app's own moves and a shrinking page aren't yours", () => {
  assert.equal(scrolled("reply", box(884), 884), "reply");
  assert.equal(scrolled("end", box(1400, 1900), 1500), "end");
  assert.equal(scrolled("reply", box(1400, 1900), 1500), "reply");
});

test("reading on through a long answer is left alone", () => {
  assert.equal(scrolled("reply", box(1000), 884), "free");
});

test("scrolling down a little during a turn still ends on the answer", () => {
  assert.equal(scrolled("end", box(700), 600), "end");
});

const turn = (over = {}) => ({ active: true, waiting: false, writing: false, sincePiece: 60_000, ...over });

test("text that is being written moves the view in steps, not line by line", () => {
  assert.equal(follows(turn({ writing: true }), "end", box(1480)), false);
  assert.equal(follows(turn({ writing: true }), "end", box(1410)), false);
  assert.equal(follows(turn({ writing: true }), "end", box(1390)), true);
});

test("growth after a turn, after sending and right after a new piece is followed", () => {
  assert.equal(follows(turn({ active: false }), "reply", box(900)), true);
  assert.equal(follows(turn({ waiting: true }), "end", box(900)), true);
  assert.equal(follows(turn({ sincePiece: 500 }), "end", box(900)), true);
  assert.equal(follows(turn(), "end", box(1470)), true);
  assert.equal(follows(turn(), "end", box(900)), false);
});

test("nothing moves the view once you scrolled away", () => {
  for (const t of [turn(), turn({ writing: true }), turn({ waiting: true }), turn({ active: false }), turn({ sincePiece: 0 })])
    assert.equal(follows(t, "free", box(0)), false);
});

test("a running turn takes the view down to the newest thing, never back up", () => {
  assert.equal(during(box(1000), null), 1500);
  assert.equal(during(box(1000), 1700), 1500);
  // A long message stops at its first line.
  assert.equal(during(box(1000), 1200), 1184);
  // You read on through it.
  assert.equal(during(box(1300), 1200), 1300);
});

test("what was said stays in view for as long as it takes to read", () => {
  assert.ok(readFor(40) < 5000);
  assert.ok(readFor(300) > 15_000);
  assert.equal(readFor(10_000), 30_000);
});
