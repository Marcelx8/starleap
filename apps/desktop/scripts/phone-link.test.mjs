import assert from "node:assert/strict";
import { test } from "node:test";
import { codeIn, joined, link, NoLink, pause, phoneName, sending, stillSending } from "../src/phone/link.ts";

const card = { task: "t", request: "r", digest: "d" };
const answers = (status, body) => {
  const asked = [];
  const get = async (url, init) => {
    asked.push({ url, ...init });
    if (status === 0) throw new TypeError("no network");
    return new Response(typeof body === "string" ? body : JSON.stringify(body), { status });
  };
  return { get, asked };
};
const why = async (p) => {
  try {
    await p;
  } catch (e) {
    return e instanceof NoLink ? e.why : `said: ${e.message}`;
  }
  return "worked";
};

test("only a pairing code is read out of the address", () => {
  assert.equal(codeIn("#pair=ABCD2345"), "ABCD2345");
  assert.equal(codeIn("#pair=ABCD-2345"), "ABCD-2345");
  for (const h of ["", "#", "#pair=", "#pair=<script>", "#pair=ABCD2345&x=1", "#other=ABCD2345"]) assert.equal(codeIn(h), null, h);
});

test("a phone gets a name to start with", () => {
  assert.equal(phoneName("Mozilla/5.0 (Linux; Android 16) Mobile"), "Android phone");
  assert.equal(phoneName("Mozilla/5.0 (iPhone; CPU)"), "iPhone");
  assert.equal(phoneName("something"), "My phone");
});

test("the key goes in a header, never in the address or a cookie", async () => {
  const { get, asked } = answers(200, { ok: true });
  const l = link("secret", get);
  await l.now(1, 2);
  await l.send("1", "hi");
  for (const a of asked) {
    assert.equal(a.headers.Authorization, "Bearer secret");
    assert.ok(!a.url.includes("secret"));
    assert.equal(a.credentials, undefined);
  }
  const p = answers(200, { key: "k" });
  assert.equal(await link("", p.get).pair("CODE", "phone"), "k");
  assert.equal(p.asked[0].headers.Authorization, undefined);
});

test("a yes says which card it's for, and as it was shown", async () => {
  const { get, asked } = answers(200, { ok: true });
  await link("k", get).answer(card, true, false);
  assert.deepEqual(JSON.parse(asked[0].body), { ...card, yes: true, sure: false, why: "" });
});

test("it tells a phone that isn't connected from an app that's closed and a computer that's asleep", async () => {
  const at = async (status, body = "") => why(link("k", answers(status, body).get).now(0, 0));
  assert.equal(await at(401), "stranger");
  assert.equal(await at(403), "login");
  assert.equal(await at(502, "bad gateway"), "closed");
  assert.equal(await at(503), "closed");
  assert.equal(await at(200, "<html>"), "closed");
  assert.equal(await at(0), "away");
});

test("the app's own reason is shown, and a dropped phone is not taken for one", async () => {
  const at = (status, body) => why(link("k", answers(status, body).get).answer(card, true, false));
  assert.equal(await at(409, { error: "This changed since you saw it." }), "said: This changed since you saw it.");
  assert.equal(await at(401, { error: "Not connected." }), "stranger");
  assert.equal(await at(502, "bad gateway"), "closed");
  assert.equal(await at(0), "away");
});

test("news without a conversation keeps the one that's there", () => {
  const a = { v: 1, l: 1, log: [{ k: "it", ts: 1, text: "a" }] };
  assert.deepEqual(joined(a, { v: 2, l: 1 }).log, a.log);
  assert.deepEqual(joined(a, { v: 3, l: 2, log: [] }).log, []);
  assert.equal(joined(null, { v: 1, l: 1 }).log, undefined);
});

test("a sent message goes once the conversation has it, one for one", () => {
  const you = (text, phone = true) => ({ k: "you", ts: 1, text, phone, images: 0 });
  const old = [you("go")];
  const two = sending(sending([], old, "1", "go"), old, "2", "go");
  // The "go" from before is not this one.
  assert.equal(stillSending(two, old), two);
  assert.equal(stillSending(two, [...old, you("go", false)]), two);
  assert.deepEqual(stillSending(two, [...old, you("go")]).map((s) => s.id), ["2"]);
  assert.equal(stillSending(two, [...old, you("go"), you("go")]).length, 0);
  const failed = [{ id: "3", text: "go", before: 0, failed: "no" }];
  assert.equal(stillSending(failed, [you("go")]), failed);
  assert.equal(sending(failed, [], "3", "go").length, 1);
});

test("it waits longer each time, but not for ever", () => {
  assert.equal(pause(1), 1000);
  assert.equal(pause(3), 4000);
  assert.equal(pause(50), 15_000);
});
