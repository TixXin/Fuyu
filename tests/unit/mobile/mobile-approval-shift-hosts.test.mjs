import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import ts from "typescript";
import { homeSnapshot } from "../../../src/mobile/src/ui/home/homeSnapshot.ts";
import { approvalTapKey, noteShift, TAP_GAP_MS, tapWait, followKey } from "../../../src/mobile/src/ui/approvals/approvalGate.ts";
import { orderShifted, protectedSnapshot, shiftTrigger } from "../../../src/mobile/src/ui/approvals/orderShift.ts";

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

test("rows below the last approval row can reorder without moving anything the user could tap", () => {
  const before = protectedSnapshot(["needs", "a1", "a2", "running", "r1", "r2", "r3"], new Set(["a1"]), "x");
  const after = protectedSnapshot(["needs", "a1", "a2", "running", "r3", "r1", "r2"], new Set(["a1"]), "x");
  assert.deepEqual(before.keys, ["needs", "a1"]);
  assert.equal(shiftTrigger(before, after), false);
});

test("a row inserted above an approval row still counts, and no approval rows means nothing to protect", () => {
  const before = protectedSnapshot(["needs", "a1", "running", "r1"], new Set(["a1"]), "");
  const after = protectedSnapshot(["needs", "t1", "a1", "running", "r1"], new Set(["a1"]), "");
  assert.equal(shiftTrigger(before, after), true);
  const none = protectedSnapshot(["needs", "t1", "running", "r1"], new Set(), "banner");
  assert.deepEqual(none, { keys: [], extra: "" });
});

test("after the clock is set back an hour a guard recovers within one gap and stays usable", () => {
  let guard = followKey(null, "k", 10_000_000);
  const back = 10_000_000 - 3_600_000;
  guard = followKey(guard, "k", back);
  assert.equal(tapWait(guard, "k", back + TAP_GAP_MS - 1, 0, 0), 1);
  assert.equal(tapWait(guard, "k", back + TAP_GAP_MS, 0, 0), 0);
  guard = followKey(guard, "k", back + 5_000);
  assert.equal(tapWait(guard, "k", back + 5_000, 0, 0), 0);
  assert.equal(tapWait(guard, "k", back + 10_000, 0, 0), 0);
});

test("the approval shown inside a home row changing counts as a shift even when the row order is the same", () => {
  const groups = [{ id: "needs", data: [{ key: "r1" }, { key: "r2" }] }, { id: "running", data: [{ key: "r3" }] }];
  const asking = (ask) => (row) => (row.key === "r1" ? ask : null);
  const first = homeSnapshot(groups, asking("approval-1"), "");
  const second = homeSnapshot(groups, asking("approval-2"), "");
  assert.equal(shiftTrigger(first, second), true);
  assert.equal(shiftTrigger(first, homeSnapshot(groups, asking("approval-1"), "")), false);
});

test("a row without an approval does not enter the home signature, rows below the last approval are cut", () => {
  const groups = [{ id: "needs", data: [{ key: "r1" }, { key: "r2" }] }, { id: "running", data: [{ key: "r3" }, { key: "r4" }] }];
  const snap = homeSnapshot(groups, (row) => (row.key === "r2" ? "a" : null), "banner");
  assert.deepEqual(snap.keys, ["group:needs", "needs:r1", "needs:r2"]);
  assert.match(snap.extra, /banner/);
  assert.match(snap.extra, /a/);
});

test("the tap key follows the content of a question as well as its identity", () => {
  assert.notEqual(approvalTapKey("id", false, "one"), approvalTapKey("id", false, "two"));
  assert.notEqual(approvalTapKey("id", false, "one"), approvalTapKey("id", true, "one"));
  assert.equal(approvalTapKey("id", true, "one"), approvalTapKey("id", true, "one"));
});

const HOSTS = [
  "src/mobile/app/(tabs)/approvals.tsx",
  "src/mobile/src/ui/session/PinnedApprovalsTray.tsx",
  "src/mobile/src/ui/home/HomeShiftWatch.tsx",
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

test("an approval card does not freeze when a hidden page changes, and never reads the system clock", () => {
  assert.ok(uses("src/mobile/src/ui/approvals/ShiftWatch.tsx", "useIsFocused") > 0);
  assert.ok(uses("src/mobile/src/ui/approvals/useTapGuard.ts", "useIsFocused") > 0);
  assert.ok(uses("src/mobile/src/ui/approvals/useWindowShift.ts", "useIsFocused") > 0);
  for (const file of ["src/mobile/src/ui/approvals/useTapGuard.ts", "src/mobile/src/ui/approvals/shiftClock.ts"]) assert.equal(uses(file, "Date.now"), 0, file);
});

function attrs(file, tag, name) {
  const full = path.resolve(file);
  const sf = ts.createSourceFile(full, readFileSync(full, "utf8"), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const found = [];
  const visit = (node) => {
    if ((ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) && node.tagName.getText() === tag) {
      for (const prop of node.attributes.properties) if (ts.isJsxAttribute(prop) && prop.name.text === name) found.push(prop.initializer?.getText() ?? "");
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);
  return found;
}

test("list content changes reach the cards through announceContent, never as a blanket shift", () => {
  for (const [file, tag] of [["src/mobile/app/(tabs)/approvals.tsx", "FlatList"], ["src/mobile/src/ui/home/SessionList.tsx", "SectionList"], ["src/mobile/src/ui/home/ComputerSections.tsx", "SectionList"]]) {
    const found = attrs(file, tag, "onContentSizeChange");
    assert.ok(found.length > 0, file);
    for (const text of found) assert.equal(text, "{announceContent}", file);
  }
});

test("every list that hosts approval cards watches its own order and reports a shift", () => {
  for (const file of HOSTS) assert.ok(uses(file, "ShiftWatch") > 0, file);
});

test("the tray also reports keyboard and screen moves", () => {
  assert.ok(uses("src/mobile/src/ui/session/PinnedApprovalsTray.tsx", "useWindowShift") > 0);
});

test("both home lists use the shared home watcher", () => {
  for (const file of ["src/mobile/src/ui/home/SessionList.tsx", "src/mobile/src/ui/home/ComputerSections.tsx"]) assert.ok(uses(file, "HomeShiftWatch") > 0, file);
});
