import assert from "node:assert/strict";
import { test } from "node:test";
import { richTranscript } from "../../../scripts/mobile/fake-desktop/data.mjs";
import { columnWidths, foldCode, hasWideBlock, hasWideMarkdown } from "../../../src/mobile/src/ui/session/markdown/layout.ts";
import { nextCut, paceChunk, PACE_MAX_MS, PACE_STEP_MS } from "../../../src/mobile/src/ui/session/markdown/pace.ts";
import { parseInline, parseMarkdown, plainText } from "../../../src/mobile/src/ui/session/markdown/parse.ts";
import { cleanTranscriptMessages } from "../../../src/mobile/src/ui/session/messageClean.ts";
import { pairTools } from "../../../src/mobile/src/ui/session/pairTools.ts";
import { buildTurns } from "../../../src/mobile/src/ui/session/turns.ts";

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

test("s-run richTranscript pure pipeline preserves the trailing markdown message with wide blocks", () => {
  const raw = richTranscript(1_700_000_000_000);
  const cleaned = cleanTranscriptMessages(raw);
  const paired = pairTools(cleaned);
  const rows = buildTurns(paired, true, null).reverse();
  assert.equal(rows[0].kind, "message");
  assert.equal(rows[0].message.role, "assistant");
  assert.equal(rows[0].message.blocks.length, 1);
  assert.equal(rows[0].message.blocks[0].kind, "text");

  const blocks = parseMarkdown(rows[0].message.blocks[0].text.trim());
  assert.deepEqual(
    blocks.map((block) => block.kind),
    ["heading", "paragraph", "list", "code", "table", "quote"],
  );
  assert.equal(hasWideBlock(blocks), true);
  assert.equal(hasWideMarkdown(rows[0].message.blocks[0].text), true);

  const code = blocks[3];
  assert.equal(code.kind, "code");
  assert.equal(foldCode(code.text, 12).hidden, 0);

  const table = blocks[4];
  assert.equal(table.kind, "table");
  const widths = columnWidths(
    table.head.map((title, column) => [plainText(title), ...table.rows.map((row) => plainText(row[column] ?? []))]),
    13.5 * 1.05,
    72,
    240,
    26,
  );
  assert.equal(widths.length, 4);
  assert.ok(widths.every((width) => Number.isFinite(width) && width >= 72 && width <= 240));

  const roundTripped = JSON.parse(JSON.stringify(raw));
  const afterReload = buildTurns(pairTools(cleanTranscriptMessages(roundTripped)), true, null).reverse();
  assert.deepEqual(afterReload[0], rows[0]);
});

test("hasWideMarkdown distinguishes code/table/rule/nested-wide-quote from plain markdown", () => {
  assert.equal(hasWideMarkdown("## Title\n\nPlain paragraph with `inline` code."), false);
  assert.equal(hasWideMarkdown("- item 1\n- item 2\n\n> simple quote"), false);
  assert.equal(hasWideMarkdown("```ts\nconst x = 1;\n```"), true);
  assert.equal(hasWideMarkdown("| A | B |\n|---|---|\n| 1 | 2 |"), true);
  assert.equal(hasWideMarkdown("---"), true);
  assert.equal(hasWideMarkdown("> ```js\n> alert(1)\n> ```"), true);
});
