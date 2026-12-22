import assert from "node:assert/strict";
import test from "node:test";
import { nodeTriedLines } from "../../../src/desktop/ui/features/plugin-kernel/nodeTried.ts";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/common.ts";

const tried = [
  { path: "D:\\nodejs\\node.exe", reason: "shared" },
  { path: "bin/node", reason: "relative" },
  { path: "/old/node", reason: "old", version: "20.1.0", minimum: "22.15.0" },
  { path: "/broken/node", reason: "broken", detail: "exit 1" },
];

test("every skipped Node is named with its reason and a way out, in both languages", () => {
  for (const { nodeTried } of [zhCN, en]) {
    const lines = nodeTriedLines(nodeTried, { state: "failed", error: "offline", tried });
    assert.equal(lines.length, tried.length + 1);
    tried.forEach((entry, index) => assert.ok(lines[index].includes(entry.path), lines[index]));
    assert.ok(lines[2].includes("20.1.0") && lines[2].includes("22.15.0"));
    assert.ok(lines.at(-1).includes("FUYU_NODE"));
  }
  assert.match(nodeTriedLines(zhCN.nodeTried, { state: "failed", error: "offline", tried })[0], /其他用户/);
});

test("nothing is said when no Node was skipped", () => {
  assert.deepEqual(nodeTriedLines(en.nodeTried, { state: "failed", error: "offline" }), []);
  assert.deepEqual(nodeTriedLines(en.nodeTried, { state: "ready" }), []);
  assert.deepEqual(nodeTriedLines(en.nodeTried, null), []);
});
