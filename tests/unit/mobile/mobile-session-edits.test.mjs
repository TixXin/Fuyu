import assert from "node:assert/strict";
import { test } from "node:test";
import { splitPatchByFile } from "../../../src/mobile/src/ui/session/editsPatch.ts";
import { cleanEditPath, middleTruncate, shownName, splitEditPath } from "../../../src/mobile/src/ui/session/editsPath.ts";
import {
  collectSessionEdits,
  defaultEditScope,
  EDIT_FILES_MAX,
  EDIT_PER_FILE_MAX,
  SESSION_EDITS_ENABLED,
  shouldShowEditsEntry,
} from "../../../src/mobile/src/ui/session/sessionEdits.ts";

const MARK = "\n...[truncated]";
let seq = 0;
const message = (role, blocks) => {
  seq += 1;
  return { id: `m${seq}`, seq, role, blocks, timestamp: 1_000 * seq };
};
const user = (value) => message("user", [{ kind: "text", text: value }]);
const edit = (path, oldText, newText, extra = {}) => ({ kind: "tool", name: "Edit", edit: { path, ...(oldText === undefined ? {} : { oldText }), ...(newText === undefined ? {} : { newText }) }, ...extra });
const patchTool = (patch, path = "ignored.rs") => ({ kind: "tool", name: "apply_patch", edit: { path, patch } });
const said = (...blocks) => message("assistant", blocks);
const summary = (result) => result.files.map((file) => [file.path, file.editCount, file.added, file.removed]);

test("edits group by file in time order and count added and removed lines from the old and new text", () => {
  const messages = [
    user("fix it"),
    said(edit("/a/x.ts", "a", "b\nc"), edit("/a/y.ts", undefined, "one\ntwo\n")),
    said(edit("/a/x.ts", "c\nd", "e")),
  ];
  const result = collectSessionEdits(messages, "all");
  assert.deepEqual(summary(result), [["/a/x.ts", 2, 3, 3], ["/a/y.ts", 1, 2, 0]]);
  assert.deepEqual([result.editCount, result.added, result.removed, result.moreFiles], [3, 5, 3, false]);
  const file = result.files[0];
  assert.equal(file.name, "x.ts");
  assert.equal(file.dir, "/a");
  assert.deepEqual(file.edits.map((item) => [item.added, item.removed]), [[2, 1], [1, 2]]);
  assert.ok(file.edits[0].seq < file.edits[1].seq);
  assert.deepEqual(file.edits[0].lines, [{ sign: "-", line: "a" }, { sign: "+", line: "b" }, { sign: "+", line: "c" }]);
});

test("messages that arrive out of order are still read in time order", () => {
  const first = { id: "z1", seq: 5, role: "assistant", blocks: [edit("/a/x.ts", "1", "2")] };
  const second = { id: "z2", seq: 3, role: "assistant", blocks: [edit("/a/x.ts", "0", "1")] };
  const result = collectSessionEdits([first, second], "all");
  assert.deepEqual(result.files[0].edits.map((item) => item.seq), [3, 5]);
});

test("the last-turn scope starts after the last real user message and the whole-chat scope covers everything", () => {
  const messages = [
    user("one"),
    said(edit("/a/old.ts", "a", "b")),
    message("user", [{ kind: "toolResult", callId: "c", output: "ok", isError: false, truncated: false }]),
    user("two"),
    said(edit("/a/new.ts", "a", "b")),
  ];
  assert.deepEqual(collectSessionEdits(messages, "last").files.map((file) => file.path), ["/a/new.ts"]);
  assert.deepEqual(collectSessionEdits(messages, "all").files.map((file) => file.path), ["/a/old.ts", "/a/new.ts"]);
  assert.deepEqual(collectSessionEdits([user("one"), said(edit("/a/old.ts", "a", "b")), user("two")], "last").files, []);
  assert.deepEqual(collectSessionEdits(null, "all").files, []);
  assert.deepEqual(collectSessionEdits([], "last").files, []);
});

test("failed edits do not count, whether the call is already paired or still waiting on its result", () => {
  const messages = [
    user("go"),
    said(edit("/a/ok.ts", "a", "b", { result: { kind: "toolResult", output: "", isError: false, truncated: false } }), edit("/a/bad.ts", "a", "b", { result: { kind: "toolResult", output: "no", isError: true, truncated: false } })),
    said({ kind: "toolUse", callId: "u1", name: "Edit", edit: { path: "/a/bad2.ts", oldText: "a", newText: "b" } }, { kind: "toolUse", callId: "u2", name: "Edit", edit: { path: "/a/pending.ts", oldText: "a", newText: "b" } }),
    message("user", [{ kind: "toolResult", callId: "u1", output: "no", isError: true, truncated: false }]),
  ];
  assert.deepEqual(collectSessionEdits(messages, "all").files.map((file) => file.path), ["/a/ok.ts", "/a/pending.ts"]);
});

test("a patch that touches several files is split under each file name by its headers", () => {
  const patch = [
    "*** Begin Patch",
    "*** Update File: src/a.rs",
    "@@",
    "-old",
    "+new",
    "+more",
    "*** Add File: src/b.rs",
    "+fresh",
    "*** Delete File: src/c.rs",
    "-gone",
    "-gone too",
    "*** End Patch",
  ].join("\n");
  const result = collectSessionEdits([user("go"), said(patchTool(patch, "src/a.rs"), edit("src/a.rs", "x", "y"))], "all");
  assert.deepEqual(summary(result), [["src/a.rs", 2, 3, 2], ["src/b.rs", 1, 1, 0], ["src/c.rs", 1, 0, 2]]);
  assert.deepEqual(result.files.map((file) => file.edits[0].op), ["update", "add", "delete"]);
  assert.equal(result.editCount, 4);
});

test("patch splitting handles git-style headers, patches without headers, and a cut-off last file", () => {
  const git = "diff --git a/one.ts b/one.ts\n--- a/one.ts\n+++ b/one.ts\n@@\n-a\n+b\ndiff --git a/two.ts b/two.ts\n--- a/two.ts\n+++ b/two.ts\n@@\n+c";
  assert.deepEqual(splitPatchByFile(git, "x").map((part) => part.path), ["one.ts", "two.ts"]);
  assert.deepEqual(splitPatchByFile("@@\n-a\n+b", "only.ts").map((part) => [part.path, part.truncated]), [["only.ts", false]]);
  assert.deepEqual(splitPatchByFile("@@\n-a\n+b", ""), []);
  const cut = `*** Update File: a.ts\n+one\n*** Update File: b.ts\n+two${MARK}`;
  assert.deepEqual(splitPatchByFile(cut, "a.ts").map((part) => [part.path, part.truncated]), [["a.ts", false], ["b.ts", true]]);
  assert.ok(!splitPatchByFile(cut, "a.ts")[1].patch.includes("truncated"));
});

test("text that the computer cut off is marked, and the marker line is not counted as a changed line", () => {
  const result = collectSessionEdits([user("go"), said(edit("/a/big.ts", "x", `line1\nline2${MARK}`), edit("/a/small.ts", "x", "y"))], "all");
  const [big, small] = result.files;
  assert.equal(big.truncated, true);
  assert.equal(big.edits[0].truncated, true);
  assert.deepEqual([big.added, big.removed], [2, 1]);
  assert.equal(small.truncated, false);
  const patched = collectSessionEdits([user("go"), said(patchTool(`*** Update File: p.ts\n+a\n+b${MARK}`, "p.ts"))], "all");
  assert.deepEqual([patched.files[0].truncated, patched.files[0].added], [true, 2]);
});

test("the file list stops at 200 files and each file keeps its first 50 edits but still counts every one", () => {
  const blocks = [];
  for (let index = 0; index < EDIT_FILES_MAX + 5; index += 1) blocks.push(edit(`/f/file-${index}.ts`, "a", "b"));
  for (let index = 0; index < EDIT_PER_FILE_MAX + 7; index += 1) blocks.push(edit("/f/file-0.ts", "a", `b${index}`));
  const result = collectSessionEdits([user("go"), said(...blocks)], "all");
  assert.equal(result.files.length, EDIT_FILES_MAX);
  assert.equal(result.moreFiles, true);
  const first = result.files[0];
  assert.equal(first.edits.length, EDIT_PER_FILE_MAX);
  assert.equal(first.editCount, 1 + EDIT_PER_FILE_MAX + 7);
  assert.equal(first.moreEdits, true);
  assert.equal(result.files[1].moreEdits, false);
  const exact = collectSessionEdits([user("go"), said(...Array.from({ length: EDIT_FILES_MAX }, (_, index) => edit(`/g/${index}`, "a", "b")))], "all");
  assert.equal(exact.moreFiles, false);
});

test("paths lose control and direction characters, and long names and folders are cut in the middle", () => {
  assert.equal(cleanEditPath("  src/\u0000a\u001b[31m.ts\u202e\u200b "), "src/a[31m.ts");
  assert.equal(cleanEditPath(42), "");
  assert.equal(cleanEditPath("\u0000\u202e"), "");
  assert.equal(cleanEditPath("x".repeat(5000)).length, 1024);
  assert.equal(cleanEditPath(`${"a".repeat(1023)}\u{1F600}`).length, 1023);
  assert.deepEqual(splitEditPath("C:\\proj\\src\\a.ts"), { name: "a.ts", dir: "C:/proj/src" });
  assert.deepEqual(splitEditPath("a.ts"), { name: "a.ts", dir: "" });
  assert.deepEqual(splitEditPath("/dir/sub/"), { name: "sub", dir: "/dir" });
  const long = `${"a".repeat(200)}.ts`;
  const shown = shownName(long);
  assert.ok(shown.length <= 80 && shown.includes("…") && shown.endsWith(".ts") && shown.startsWith("aaa"));
  assert.equal(middleTruncate("short", 80), "short");
  const messages = [user("go"), said(edit("/a/\u0000evil\u202e.ts", "a", "b"), edit("/a/evil.ts", "c", "d"), edit("\u0000\u202e", "a", "b"), edit("", "a", "b"))];
  assert.deepEqual(summary(collectSessionEdits(messages, "all")), [["/a/evil.ts", 2, 2, 2]]);
});

test("odd data from the computer is ignored instead of breaking the list", () => {
  const messages = [
    user("go"),
    said(
      { kind: "tool", name: "Edit", edit: { path: 7, oldText: "a", newText: "b" } },
      { kind: "tool", name: "Edit", edit: { path: "/a/x.ts", oldText: 5, newText: { evil: true } } },
      { kind: "tool", name: "Edit", edit: null },
      { kind: "tool", name: "Bash" },
    ),
  ];
  assert.deepEqual(summary(collectSessionEdits(messages, "all")), [["/a/x.ts", 1, 0, 0]]);
});

test("many small edits and one very long line stay fast", () => {
  const blocks = Array.from({ length: 20_000 }, (_, index) => edit(`/many/${index % 300}.ts`, "a", "b"));
  const started = performance.now();
  const result = collectSessionEdits([user("go"), said(...blocks)], "all");
  assert.equal(result.files.length, EDIT_FILES_MAX);
  assert.equal(result.moreFiles, true);
  const huge = collectSessionEdits([user("go"), said(edit("/h/a.ts", "x".repeat(5_000_000), "y".repeat(5_000_000)), patchTool(`*** Update File: h/b.ts\n+${"z".repeat(5_000_000)}`))], "all");
  assert.ok(huge.files.every((file) => file.edits[0].lines.every((line) => line.line.length <= 64 * 1024)));
  assert.ok(performance.now() - started < 5000);
});

test("the entry shows only when the loaded conversation has edits and the switch is on", () => {
  const withEdits = collectSessionEdits([user("go"), said(edit("/a/x.ts", "a", "b"))], "all");
  const without = collectSessionEdits([user("go"), said({ kind: "text", text: "no edits" })], "all");
  assert.equal(shouldShowEditsEntry(withEdits, true), true);
  assert.equal(shouldShowEditsEntry(without, true), false);
  assert.equal(shouldShowEditsEntry(null, true), false);
  assert.equal(shouldShowEditsEntry(withEdits, false), false);
  assert.equal(shouldShowEditsEntry(withEdits), SESSION_EDITS_ENABLED);
});

test("the page opens on the last round unless only earlier rounds have edits", () => {
  const messages = [user("one"), said(edit("/a/old.ts", "a", "b")), user("two"), said({ kind: "text", text: "just talk" })];
  const last = collectSessionEdits(messages, "last");
  const all = collectSessionEdits(messages, "all");
  assert.equal(defaultEditScope(last, all), "all");
  const none = collectSessionEdits([user("one")], "all");
  assert.equal(defaultEditScope(none, none), "last");
  assert.equal(defaultEditScope(all, all), "last");
});
