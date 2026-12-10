import assert from "node:assert/strict";
import test from "node:test";
import { addPieces, EMPTY_QUEUE, moveKey, queueParts, queueRows, queueSteps, removeKey, toggleEntry } from "../../../src/desktop/ui/features/clipboard/pasteQueue.ts";
import { MAX_SPLIT_PARTS, nextSplitMode, splitText } from "../../../src/desktop/ui/features/clipboard/splitText.ts";

const item = (id, text) => ({ id, kind: "text", text, preview: text, hash: "", createdAt: 1, copiedAt: 1, favorite: false });

test("the paste queue keeps entries and split pieces in one order, and skips entries deleted meanwhile", () => {
  let queue = toggleEntry(toggleEntry(EMPTY_QUEUE, "a"), "b");
  queue = addPieces(queue, ["one", "two"], 7);
  assert.deepEqual(queue.keys, ["a", "b", "piece:7-0", "piece:7-1"]);
  const rows = queueRows(queue, [item("b", "B")]);
  assert.deepEqual(rows.map((row) => row.text), ["B", "one", "two"]);
  assert.deepEqual(queueSteps(rows), [{ kind: "entry", id: "b" }, { kind: "text", text: "one" }, { kind: "text", text: "two" }]);
  assert.deepEqual(queueParts(rows).map((part) => (typeof part === "string" ? part : part.id)), ["b", "one", "two"]);
  assert.equal(addPieces(queue, [], 8), queue);
});

test("moving, skipping and toggling change only what they name", () => {
  const queue = addPieces(toggleEntry(EMPTY_QUEUE, "a"), ["x", "y"], 1);
  assert.deepEqual(moveKey(queue, "piece:1-1", "a").keys, ["piece:1-1", "a", "piece:1-0"]);
  assert.deepEqual(moveKey(queue, "a", "piece:1-1").keys, ["piece:1-0", "piece:1-1", "a"]);
  assert.equal(moveKey(queue, "a", "a"), queue);
  assert.equal(moveKey(queue, "gone", "a"), queue);
  const skipped = removeKey(queue, "piece:1-0");
  assert.deepEqual(skipped.keys, ["a", "piece:1-1"]);
  assert.equal("piece:1-0" in skipped.pieces, false);
  assert.equal(removeKey(queue, "gone"), queue);
  assert.deepEqual(toggleEntry(queue, "a").keys, ["piece:1-0", "piece:1-1"]);
});

test("splitting by line, comma, tab, a separator or a regex trims pieces and drops empty ones", () => {
  assert.deepEqual(splitText("a\r\n b \n\nc", "lines", "").parts, ["a", "b", "c"]);
  assert.deepEqual(splitText("甲，乙,丙、丁", "comma", "").parts, ["甲", "乙", "丙", "丁"]);
  assert.deepEqual(splitText("a\tb", "tab", "").parts, ["a", "b"]);
  assert.deepEqual(splitText("a || b", "custom", "||").parts, ["a", "b"]);
  assert.deepEqual(splitText("a || b", "custom", "").parts, ["a || b"]);
  assert.deepEqual(splitText("a1b22c", "regex", "\\d+").parts, ["a", "b", "c"]);
  assert.deepEqual(splitText("x", "regex", "[").parts, []);
  assert.equal(splitText("x", "regex", "[").error, true);
  assert.equal(splitText("abc", "regex", "\\s*").error, true);
  const many = splitText(Array.from({ length: MAX_SPLIT_PARTS + 3 }, (_, index) => `p${index}`).join("\n"), "lines", "");
  assert.equal(many.parts.length, MAX_SPLIT_PARTS);
  assert.equal(many.more, 3);
  assert.equal(nextSplitMode("regex"), "lines");
  assert.equal(nextSplitMode("lines", true), "regex");
});
