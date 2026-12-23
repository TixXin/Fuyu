import assert from "node:assert/strict";
import test from "node:test";
import { coversFor, edgeColor, fitText, splitTranslation, translationBlocks, wrapText } from "../../../src/desktop/ui/features/screenshot/translateInPlace.ts";
import { translateBlocksWithAutoDirection } from "../../../src/desktop/ui/utils/translationDirection.mjs";

const word = (text, x, y, width) => ({ text, x, y, width, height: 20 });

test("wrapped lines become one block to translate, while items and far-apart lines stay apart", () => {
  const lines = [
    [word("The", 100, 100, 60), word("quick", 170, 100, 100), word("brown", 280, 100, 100), word("fox", 390, 100, 60), word("jum-", 460, 100, 80)],
    [word("ped", 100, 128, 60), word("over", 170, 128, 80), word("it.", 260, 128, 40)],
    [word("1.", 100, 156, 20), word("Next", 130, 156, 80)],
    [word("Far", 100, 260, 60), word("below", 170, 260, 100)],
  ];
  const blocks = translationBlocks(lines);
  assert.deepEqual(blocks.map((block) => block.text), ["The quick brown fox jumped over it.", "1. Next", "Far below"]);
  assert.deepEqual(blocks[0].rect, { x: 97, y: 97, width: 446, height: 54 }, "the block covers both lines with a little room");
  assert.equal(blocks[0].size, 20);
  assert.deepEqual(translationBlocks([[word("  ", 0, 0, 10)]]), [], "blank words make no block");
});

test("the cover takes the colour most of the block's edge has, not the text's", () => {
  const width = 20;
  const height = 10;
  const data = new Uint8ClampedArray(width * height * 4);
  for (let at = 0; at < data.length; at += 4) data.set([250, 248, 240, 255], at);
  for (let y = 3; y < 7; y += 1) for (let x = 5; x < 15; x += 1) data.set([10, 10, 10, 255], (y * width + x) * 4);
  assert.equal(edgeColor({ width, height, data }, { x: 4, y: 2, width: 12, height: 6 }), "#FAF8F0");
  assert.equal(edgeColor({ width, height, data }, { x: 100, y: 100, width: 5, height: 5 }), "#FFFFFF", "outside the picture it falls back to white");
});

test("translated text wraps by word, CJK by character, and shrinks until it fits the box", () => {
  const measure = (text) => [...text].length * 10;
  assert.deepEqual(wrapText(measure, "one two three four", 90), ["one two", "three", "four"]);
  assert.deepEqual(wrapText(measure, "浮屿是一个效率工具", 40), ["浮屿是一", "个效率工", "具"]);
  assert.deepEqual(wrapText(measure, "unbreakableword", 30), ["unbreakableword"], "a word longer than the box still shows on its own line");
  const sized = (text, size) => [...text].length * size * 0.5;
  const fit = fitText(sized, "one two three four five six", 100, 30, 20);
  assert.ok(fit.size < 20 && fit.lines.length * fit.size * 1.2 <= 30, "it gets smaller until the lines fit");
  assert.equal(fitText(sized, "short", 100, 30, 20).size, 20, "text that fits keeps its size");
  assert.equal(fitText(sized, "x ".repeat(200), 50, 10, 20).size, 8, "it never goes below a readable size");
});

test("one request's answer is split back per block only when the line count matches", () => {
  assert.deepEqual(splitTranslation(2, "你好\n\n世界\n"), ["你好", "世界"]);
  assert.equal(splitTranslation(3, "你好\n世界"), null, "a different count means asking block by block");
});

test("each translated block becomes a cover in its own place with readable text", () => {
  const blocks = [{ text: "Hello", rect: { x: 10, y: 20, width: 100, height: 30 }, size: 22 }, { text: "World", rect: { x: 0, y: 0, width: 5, height: 5 }, size: 10 }];
  const covers = coversFor(blocks, ["你好", " "], null);
  assert.deepEqual(covers, [{ kind: "cover", color: "#000000", background: "#FFFFFF", text: "你好", size: 22, from: { x: 10, y: 20 }, to: { x: 110, y: 50 } }], "an empty translation leaves the original showing");
});

test("in-place auto translation sends mixed Chinese and English blocks with explicit per-direction batches", async () => {
  const requests = [];
  const { texts: out } = await translateBlocksWithAutoDirection(
    ["中文界面标题", "Error: timeout 一二三四", "Click to continue"],
    "auto",
    async (text, direction) => {
      requests.push({ text, direction });
      return text
        .split("\n")
        .map((line) => `${direction}:${line}`)
        .join("\n");
    },
  );
  assert.deepEqual(requests, [
    { text: "中文界面标题", direction: "zh-en" },
    { text: "Error: timeout 一二三四\nClick to continue", direction: "en-zh" },
  ]);
  assert.deepEqual(out, [
    "zh-en:中文界面标题",
    "en-zh:Error: timeout 一二三四",
    "en-zh:Click to continue",
  ]);
});
