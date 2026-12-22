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
