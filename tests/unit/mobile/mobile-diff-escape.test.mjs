import assert from "node:assert/strict";
import { test } from "node:test";
import { DIFF_LINE_MAX, escapeDiffLine } from "../../../src/mobile/src/ui/session/diffEscape.ts";

const code = (value) => String.fromCodePoint(value);

test("direction controls and invisible characters in a changed line show as code points", () => {
  assert.equal(escapeDiffLine(`if (x) ${code(0x202e)}return`), "if (x) ⟦U+202E⟧return");
  assert.equal(escapeDiffLine(`a${code(0x200b)}b${code(0x2066)}c`), "a⟦U+200B⟧b⟦U+2066⟧c");
  assert.equal(escapeDiffLine(`a${code(0xa0)}b${code(0x7f)}`), "a⟦U+00A0⟧b⟦U+007F⟧");
  assert.equal(escapeDiffLine(`x${code(0xe0041)}`), "x⟦U+E0041⟧");
});

test("ordinary code keeps its spaces, tabs, indentation and non-Latin text", () => {
  for (const line of ["    return 1;", "\tfoo()\t// 注释", "  trailing  ", "const s = 'é 日本 😀';", ""]) {
    assert.equal(escapeDiffLine(line), line);
  }
});

test("a literal opening mark is doubled so a line cannot fake an escape", () => {
  assert.equal(escapeDiffLine("⟦U+202E⟧"), "⟦⟦U+202E⟧");
});

test("a Windows line ending does not clutter the line", () => {
  assert.equal(escapeDiffLine("abc\r"), "abc");
  assert.equal(escapeDiffLine("a\rb"), "a⟦U+000D⟧b");
});

test("a very long line is cut before it is processed and still hides nothing in what it shows", () => {
  const long = `${"a".repeat(DIFF_LINE_MAX)}${code(0x202e)}tail`;
  const out = escapeDiffLine(long);
  assert.equal(out, `${"a".repeat(DIFF_LINE_MAX)}…`);
  const edge = `${"a".repeat(DIFF_LINE_MAX - 1)}${code(0x202e)}${code(0x202e)}`;
  assert.equal(escapeDiffLine(edge), `${"a".repeat(DIFF_LINE_MAX - 1)}⟦U+202E⟧…`);
});
