import assert from "node:assert/strict";
import { test } from "node:test";
import { addressMoves, planConfig } from "../../../src/desktop/ui/utils/pluginConfigMerge.mjs";

test("a field that only mentions an address word, and a plain number, do not wait", () => {
  const ordinary = { apiVersion: ["v1", "2024-10-01"], apiTimeout: ["30", "60"], baseFontSize: ["14px", "16px"], baseCurrency: ["EUR", "USD"], city: ["101010100", "101020100"], qq: ["12345678", "1234567890"], day: ["20261222", "20261223"], clock: ["%H:%M", "%I:%M %p"], opacity: ["100%", "50%"] };
  for (const [key, [from, to]] of Object.entries(ordinary)) {
    for (const before of [from, ""]) {
      assert.deepEqual(planConfig({ [key]: to }, { values: { [key]: before, token: "x" }, hasSecrets: true }), { values: { [key]: to }, held: [], kept: [] }, key);
    }
  }
  assert.deepEqual(planConfig({ apiTimeout: "b.example" }, { values: { apiTimeout: "30" }, hasSecrets: true }).held, ["apiTimeout"]);
  for (const key of ["address", "ip", "gateway", "apiBase", "api"]) assert.deepEqual(planConfig({ [key]: "3232235777" }, { values: { [key]: "" }, hasSecrets: true }).held, [key]);
  assert.deepEqual(planConfig({ box: "3232235777" }, { values: { box: "nas.example" }, hasSecrets: true }).held, ["box"]);
});

test("a very long value waits instead of being read, and is shown shortened", () => {
  for (const text of [`${"a".repeat(15000)}=`, "word ".repeat(200000), `${"a.".repeat(100000)}=`]) {
    const start = performance.now();
    assert.deepEqual(planConfig({ icon: text }, { values: { icon: "q", token: "x" }, hasSecrets: false }).held, ["icon"]);
    assert.ok(performance.now() - start < 2000, "a long value is not read through");
    assert.ok(addressMoves({ icon: "q" }, { icon: text }, true)[0].value.length < 200);
  }
});

test("beside a key, what picks an entry waits together with the list it picks from", () => {
  const [a, b, n] = ["a.example", "b.example", "n.example"];
  const pick = (servers, more) => ({ servers, ...more, city: "Paris" });
  const plan = (theirs, mine) => planConfig({ ...theirs, city: "Rome" }, { values: mine, hasSecrets: true });
  const named = (...names) => names.map((name) => ({ name, id: `id-${name}`, url: `${name}.example` }));
  const waits = [
    [pick([n, a, b], { active: 1 }), pick([a, b], { active: 0 })],
    [pick([n, a, b], { active: 0 }), pick([a, b], { active: 1 })],
    [pick(named("n", "a"), { active: "n" }), pick(named("a"), { active: "a" })],
    [pick(named("n", "a"), { active: "id-n" }), pick(named("a"), { active: "id-a" })],
    [pick(named("n", "a"), { active: "" }), pick(named("a"), { active: "a" })],
    [pick({ home: n, work: b }, { active: "work" }), pick({ home: a, work: b }, { active: "home" })],
  ];
  for (const [theirs, mine] of waits) {
    assert.deepEqual(plan(theirs, mine), { values: { city: "Rome" }, held: ["servers", "active"], kept: [] }, JSON.stringify(theirs));
    assert.deepEqual(planConfig(theirs, { values: mine, hasSecrets: true }, true).values.active, theirs.active, "agreed");
  }
  assert.deepEqual(plan(pick([n, a], { every: 30, mode: "dark", on: true }), pick([a], { every: 60, mode: "light", on: false })), { values: { every: 30, mode: "dark", on: true, city: "Rome" }, held: ["servers"], kept: [] });
  assert.deepEqual(plan(pick([b, a], { active: 1 }), pick([a, b], { active: 0 })), { values: { servers: [b, a], active: 1, city: "Rome" }, held: [], kept: [] });
  assert.deepEqual(planConfig(pick([n, a], { active: 1 }), { values: pick([a], { active: 0 }), hasSecrets: false }).held, []);
});

test("what picks an entry stays with a list of keys that is kept here", () => {
  const mine = { accounts: [{ name: "w", token: "T1" }, { name: "h", token: "T2" }], active: 0 };
  assert.deepEqual(planConfig({ accounts: [{ name: "h" }], active: 1 }, { values: mine, hasSecrets: false }), { values: { accounts: mine.accounts }, held: [], kept: ["accounts", "active"] });
  const folders = { folders: [{ name: "x", path: "/Users/me/x" }], columns: 1, token: "T" };
  assert.equal(planConfig({ folders: [{ name: "y" }], columns: 0 }, { values: folders, hasSecrets: false }).values.columns, 0);
});
