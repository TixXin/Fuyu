import assert from "node:assert/strict";
import { test } from "node:test";
import { summarizeEdit } from "../../../src/mobile/src/ui/session/editsScan.ts";
import { pairTools } from "../../../src/mobile/src/ui/session/pairTools.ts";
import { collectSessionEdits } from "../../../src/mobile/src/ui/session/sessionEdits.ts";
import { expandFileChange, fileChanges } from "../../../src/mobile/src/ui/session/turnEdits.ts";
import { buildTurns } from "../../../src/mobile/src/ui/session/turns.ts";

let seq = 0;
const message = (role, blocks) => {
  seq += 1;
  return { id: `t${seq}`, seq, role, blocks, timestamp: 1_000 * seq };
};
const user = (text) => message("user", [{ kind: "text", text }]);
const done = (callId, extra = {}) => ({ kind: "toolResult", callId, output: "ok", isError: false, truncated: false, ...extra });
const use = (callId, name, edit) => ({ kind: "toolUse", callId, name, input: "{}", edit });
const patchUse = (callId, patch) => use(callId, "apply_patch", { path: "first.rs", patch });
const conversation = (...calls) => {
  const uses = calls.map((call) => call.use);
  const results = calls.map((call) => call.result ?? done(call.use.callId));
  return [user("go"), message("assistant", uses), message("user", results), message("assistant", [{ kind: "text", text: "done" }])];
};
const cardOf = (messages) => buildTurns(pairTools(messages), false).find((row) => row.kind === "changes");
const rows = (files) => files.map((file) => [file.path, file.added, file.removed]);
const MULTI = "*** Begin Patch\n*** Update File: a.rs\n@@\n-one\n+two\n+three\n*** Add File: b.rs\n+x\n+y\n*** Update File: c.rs\n@@\n-gone\n*** End Patch";

test("a patch that touches three files shows the same files and numbers on the card and in the edits list", () => {
  const messages = conversation({ use: patchUse("p1", MULTI) });
  const card = cardOf(messages);
  const list = collectSessionEdits(messages, "all", false);
  assert.deepEqual(rows(card.files), [["a.rs", 2, 1], ["b.rs", 2, 0], ["c.rs", 0, 1]]);
  assert.deepEqual(rows(card.files), list.files.map((file) => [file.path, file.added, file.removed]));
  assert.deepEqual(card.files.map((file) => file.id), list.files.map((file) => file.id));
  const group = buildTurns(pairTools(messages), false).find((row) => row.kind === "work");
  assert.equal(group.files.length, 3);
});

test("a Codex move shows under its new name on the card, like in the list", () => {
  const patch = "*** Begin Patch\n*** Update File: README.md\n*** Move to: docs/readme.md\n@@\n-a\n+b\n*** End Patch";
  const messages = conversation({ use: patchUse("p1", patch) });
  assert.deepEqual(rows(cardOf(messages).files), [["docs/readme.md", 1, 1]]);
});

test("the kernel's own counts win for a single-file call, and a failed call is left out, as in the list", () => {
  const edit = (path) => ({ path, oldText: "a", newText: "b\nc" });
  const messages = conversation(
    { use: use("c1", "Edit", edit("/a/x.ts")), result: done("c1", { added: 7, removed: 4 }) },
    { use: use("c2", "Edit", edit("/a/y.ts")), result: done("c2", { isError: true }) },
    { use: use("c3", "Edit", edit("/a/z.ts")) },
  );
  const card = cardOf(messages);
  assert.deepEqual(rows(card.files), [["/a/x.ts", 7, 4], ["/a/z.ts", 2, 1]]);
  assert.deepEqual(rows(card.files), collectSessionEdits(messages, "all", false).files.map((file) => [file.path, file.added, file.removed]));
});

test("different raw paths stay different rows on the card even when they look alike", () => {
  const paths = ["/p/config.ts", `/p/config.ts${String.fromCodePoint(0x200b)}`, "/p/config.ts "];
  const messages = conversation(...paths.map((path, index) => ({ use: use(`c${index}`, "Edit", { path, oldText: "a", newText: "b" }) })));
  assert.deepEqual(cardOf(messages).files.map((file) => file.path), paths);
});

test("a call without structured edit data still lands on the card from its input, and joins a file the same way", () => {
  const legacy = { kind: "tool", name: "Edit", input: JSON.stringify({ file_path: "/a/x.ts", old_string: "a", new_string: "b\nc" }), result: done("l1") };
  const structured = { kind: "tool", name: "Edit", edit: { path: "/a/x.ts", oldText: "q", newText: "r" }, result: done("l2") };
  const files = fileChanges([legacy, structured]);
  assert.deepEqual(rows(files), [["/a/x.ts", 3, 2]]);
  assert.equal(files[0].editCount, 2);
  const detail = expandFileChange([legacy, structured], files[0]);
  assert.equal(detail.length, 2);
  assert.ok(detail.every((edit) => edit.lines.length > 0));
});

test("the card pass does not expand lines, and reuses the per-edit cache between rebuilds", () => {
  const big = `${"line\n".repeat(900)}end`;
  const edit = { path: "/big.ts", oldText: big, newText: big };
  const call = { use: use("c1", "Edit", edit) };
  const first = fileChanges(pairTools(conversation(call))[1].blocks);
  const again = fileChanges(pairTools(conversation(call))[1].blocks);
  assert.deepEqual(rows(first), rows(again));
  assert.equal(summarizeEdit(edit, "Edit"), summarizeEdit(edit, "Edit"));
  assert.equal(Object.keys(first[0]).includes("lines"), false);
  const detail = expandFileChange(pairTools(conversation(call))[1].blocks, first[0]);
  assert.equal(detail.length, 1);
  assert.ok(detail[0].lines.length <= 400 && detail[0].hidden > 0);
});

test("opening one file of the card expands only that file, even after many big files", () => {
  const body = `${"x\n".repeat(399)}x`;
  const calls = Array.from({ length: 60 }, (_, index) => ({ use: use(`c${index}`, "Edit", { path: `/f/${index}.ts`, oldText: body, newText: body }) }));
  const steps = pairTools(conversation(...calls))[1].blocks;
  const files = fileChanges(steps);
  assert.equal(files.length, 60);
  const last = files[59];
  const detail = expandFileChange(steps, last);
  assert.deepEqual(detail.map((edit) => edit.lines.length), [400]);
  assert.equal(expandFileChange(steps, files[0])[0].lines.length > 0, true);
});

test("calls without structured edit data keep a bounded detail view: 400 lines an edit and 50 edits a file", () => {
  const input = JSON.stringify({ file_path: "/a/old.ts", old_string: "x\n".repeat(900), new_string: "y\n".repeat(900) });
  const calls = Array.from({ length: 60 }, (_, index) => ({ kind: "tool", name: "Edit", input, result: done(`o${index}`) }));
  const files = fileChanges(calls);
  assert.equal(files.length, 1);
  assert.equal(files[0].editCount, 60);
  const detail = expandFileChange(calls, files[0]);
  assert.equal(detail.length, 50);
  assert.ok(detail.every((edit) => edit.lines.length === 400 && edit.hidden > 0));
  assert.equal(detail.reduce((sum, edit) => sum + edit.lines.length, 0), 50 * 400);
  const few = expandFileChange(calls.slice(0, 10), fileChanges(calls.slice(0, 10))[0]);
  assert.deepEqual(few.map((edit) => edit.lines.length), Array(10).fill(400));
});

test("a long path on the card carries the same tag as in the list", () => {
  const path = `/${"d".repeat(1200)}/x.ts`;
  const messages = conversation({ use: use("c1", "Edit", { path, oldText: "a", newText: "b" }) });
  const card = cardOf(messages).files[0];
  const list = collectSessionEdits(messages, "all", false).files[0];
  assert.match(card.tag, /^[0-9a-f]{6}$/);
  assert.equal(card.tag, list.tag);
  const legacy = fileChanges([{ kind: "tool", name: "Edit", input: JSON.stringify({ file_path: path, old_string: "a", new_string: "b" }), result: done("l") }]);
  assert.equal(legacy[0].tag, list.tag);
});
