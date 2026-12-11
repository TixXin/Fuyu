import assert from "node:assert/strict";
import { test } from "node:test";
import { columnWidths, foldCode } from "../../../src/mobile/src/ui/session/markdown/layout.ts";
import { nextCut, paceChunk, PACE_MAX_MS, PACE_STEP_MS } from "../../../src/mobile/src/ui/session/markdown/pace.ts";
import { parseInline, parseMarkdown, plainText } from "../../../src/mobile/src/ui/session/markdown/parse.ts";

test("a fenced block keeps its language, file name and every line, untouched by inline rules", () => {
  const [block] = parseMarkdown("```rust resize.rs\nlet a = **b**;\n\n// `x`\n```");
  assert.deepEqual(block, { kind: "code", lang: "rust", file: "resize.rs", text: "let a = **b**;\n\n// `x`", open: false });
  assert.equal(parseMarkdown("```ts:src/a.ts\nx\n```")[0].file, "src/a.ts");
  assert.equal(parseMarkdown('```tsx title="App.tsx"\nx\n```')[0].file, "App.tsx");
});

test("a reply cut off inside a code fence still shows the code instead of swallowing it as text", () => {
  const blocks = parseMarkdown("Here:\n```py\nprint(1)");
  assert.equal(blocks.length, 2);
  assert.deepEqual(blocks[1], { kind: "code", lang: "py", file: "", text: "print(1)", open: true });
});

test("tables keep columns aligned to the header, honour escaped pipes and pipes inside code", () => {
  const [table] = parseMarkdown("| Monitor | Scale | Note |\n|:--|--:|:-:|\n| Main | 150% | a \\| b |\n| Second | `x|y` |");
  assert.equal(table.kind, "table");
  assert.deepEqual(table.align, ["left", "right", "center"]);
  assert.deepEqual(table.rows.map((row) => row.map(plainText)), [
    ["Main", "150%", "a | b"],
    ["Second", "x|y", ""],
  ]);
});

test("lists keep nesting depth, numbering and task boxes", () => {
  const [list] = parseMarkdown("- one\n  - inner\n- [x] done\n- [ ] todo\n\n1. first\n2. second");
  assert.deepEqual(
    list.items.map((item) => [item.depth, item.marker, item.task, plainText(item.inline)]),
    [
      [0, "•", undefined, "one"],
      [1, "•", undefined, "inner"],
      [0, "•", true, "done"],
      [0, "•", false, "todo"],
      [0, "1.", undefined, "first"],
      [0, "2.", undefined, "second"],
    ],
  );
});

test("inline marks nest, escapes stay literal and snake_case words are not italic", () => {
  assert.deepEqual(parseInline("**bold `code` here** and \\*not\\*"), [
    { kind: "strong", children: [{ kind: "text", text: "bold " }, { kind: "code", text: "code" }, { kind: "text", text: " here" }] },
    { kind: "text", text: " and *not*" },
  ]);
  assert.deepEqual(parseInline("call scale_factor_now please"), [{ kind: "text", text: "call scale_factor_now please" }]);
  const [link] = parseInline("[docs](https://example.com/a)");
  assert.equal(link.kind, "link");
  assert.equal(link.href, "https://example.com/a");
});

test("a bare URL ends before trailing punctuation", () => {
  const out = parseInline("see https://example.com/a.");
  assert.equal(out[1].href, "https://example.com/a");
  assert.deepEqual(out[2], { kind: "text", text: "." });
});

test("headings, quotes and rules become their own blocks", () => {
  assert.deepEqual(
    parseMarkdown("## Why\n> quoted **x**\n---\ntext").map((block) => block.kind),
    ["heading", "quote", "rule", "paragraph"],
  );
});

test("code folds after the kept lines only when more than two lines would hide", () => {
  const lines = (n) => Array.from({ length: n }, (_, index) => `line ${index + 1}`).join("\n");
  assert.deepEqual(foldCode(lines(14), 12), { head: lines(14), hidden: 0 });
  const folded = foldCode(lines(20), 12);
  assert.equal(folded.hidden, 8);
  assert.equal(folded.head.split("\n").length, 12);
});

test("table columns are sized by their widest cell, wider for Chinese, inside the bounds", () => {
  const [latin, cjk, huge] = columnWidths([["abcd"], ["中文中文"], ["x".repeat(500)]], 10, 40, 200, 20);
  assert.ok(cjk > latin);
  assert.equal(huge, 200);
  assert.equal(columnWidths([[""]], 10, 40, 200, 20)[0], 40);
});

test("paced text always reaches the end within the time cap and never splits a surrogate pair", () => {
  const text = "😀".repeat(300) + " done";
  let shown = 0;
  let steps = 0;
  while (shown < text.length) {
    const next = nextCut(text, shown, paceChunk(text.length));
    assert.ok(next > shown);
    const code = text.charCodeAt(next - 1);
    assert.ok(!(code >= 0xd800 && code <= 0xdbff), `cut inside a pair at ${next}`);
    shown = next;
    steps += 1;
  }
  assert.ok(steps <= Math.ceil(PACE_MAX_MS / PACE_STEP_MS) + 1);
});
