import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import ts from "typescript";
import { approvalTapKey, noteShift, TAP_GAP_MS, tapWait, followKey } from "../../../src/mobile/src/ui/approvals/approvalGate.ts";
import { orderShifted, shiftTrigger } from "../../../src/mobile/src/ui/approvals/orderShift.ts";

test("a row inserted above the others moves them even though nothing is mounted or unmounted", () => {
  assert.equal(orderShifted(["a", "b"], ["new", "a", "b"]), true);
  assert.equal(orderShifted(["a", "b", "c"], ["b", "a", "c"]), true);
  assert.equal(orderShifted(["a", "b", "c"], ["a", "c"]), true);
});

test("cards added at the end or an identical order move nothing that was already there", () => {
  assert.equal(orderShifted(["a", "b"], ["a", "b"]), false);
  assert.equal(orderShifted(["a", "b"], ["a", "b", "c"]), false);
  assert.equal(orderShifted([], ["a"]), false);
  assert.equal(orderShifted(null, ["a"]), false);
});

test("a banner or keyboard change counts as a shift even when the keys are the same", () => {
  assert.equal(shiftTrigger({ keys: ["a"], extra: "" }, { keys: ["a"], extra: "partial-error" }), true);
  assert.equal(shiftTrigger({ keys: ["a"], extra: "x" }, { keys: ["a"], extra: "x" }), false);
  assert.equal(shiftTrigger(null, { keys: ["a"], extra: "x" }), false);
});

test("a shift never holds a button longer than the gap, even if the clock was set back", () => {
  const guard = followKey(null, "k", 0);
  const shiftedAt = noteShift(0, 1_000_000);
  assert.equal(tapWait(guard, "k", 10_000, 0, shiftedAt), TAP_GAP_MS);
  assert.equal(tapWait(guard, "k", 10_000, 5_000_000, 0), TAP_GAP_MS);
  assert.equal(noteShift(1_000_000, 10_000), 10_000);
});

test("the tap key follows the content of a question as well as its identity", () => {
  assert.notEqual(approvalTapKey("id", false, "one"), approvalTapKey("id", false, "two"));
  assert.notEqual(approvalTapKey("id", false, "one"), approvalTapKey("id", true, "one"));
  assert.equal(approvalTapKey("id", true, "one"), approvalTapKey("id", true, "one"));
});

const HOSTS = [
  "src/mobile/app/(tabs)/approvals.tsx",
  "src/mobile/src/ui/session/PinnedApprovalsTray.tsx",
  "src/mobile/src/ui/home/SessionList.tsx",
  "src/mobile/src/ui/home/ComputerSections.tsx",
];

function uses(file, name) {
  const full = path.resolve(file);
  const sf = ts.createSourceFile(full, readFileSync(full, "utf8"), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  let count = 0;
  const visit = (node) => {
    if (ts.isCallExpression(node) && node.expression.getText() === name) count += 1;
    if ((ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) && node.tagName.getText() === name) count += 1;
    ts.forEachChild(node, visit);
  };
  visit(sf);
  return count;
}

test("every list that hosts approval cards watches its own order and reports a shift", () => {
  for (const file of HOSTS) assert.ok(uses(file, "ShiftWatch") > 0, file);
});

test("the tray also reports keyboard and screen moves", () => {
  assert.ok(uses("src/mobile/src/ui/session/PinnedApprovalsTray.tsx", "useWindowShift") > 0);
});
