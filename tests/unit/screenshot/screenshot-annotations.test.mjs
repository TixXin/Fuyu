import assert from "node:assert/strict";
import test from "node:test";
import {
  EMPTY_HISTORY,
  addAnnotation,
  arrowGeometry,
  extendAnnotation,
  isMeaningful,
  lineWidth,
  magnifiedSource,
  mosaicBlock,
  nextNumber,
  normalizedRect,
  redoAnnotation,
  rememberColor,
  startAnnotation,
  textOn,
  textSize,
  undoAnnotation,
} from "../../../src/desktop/ui/features/screenshot/annotations.ts";
import { normalizeAnnotationStyle } from "../../../src/desktop/ui/features/screenshot/storage.ts";

const STYLE = { color: "#FF3B30", level: 1, fill: "none", box: false, recent: [] };

test("a line is as thick in CSS pixels on every monitor: picture pixels grow with the scale", () => {
  assert.equal(lineWidth(1, 1), 4);
  assert.equal(lineWidth(1, 1.5), 6);
  assert.equal(lineWidth(2, 2), 16);
  assert.equal(textSize(0, 1.5), 24);
  assert.equal(mosaicBlock(2), 6);
  assert.equal(mosaicBlock(12), 36);
});

test("each tool starts its own shape; text starts nothing (it is typed first), a number is placed at once", () => {
  const at = { x: 10, y: 20 };
  assert.deepEqual(startAnnotation("rect", at, STYLE, 1, []), { kind: "rect", color: "#FF3B30", width: 4, from: at, to: at });
  assert.deepEqual(startAnnotation("pen", at, STYLE, 1, []), { kind: "pen", color: "#FF3B30", width: 4, points: [at] });
  assert.equal(startAnnotation("highlighter", at, STYLE, 1, []).width, 16);
  assert.equal(startAnnotation("text", at, STYLE, 1, []), null);
  const first = startAnnotation("number", at, STYLE, 1, []);
  assert.equal(first.value, 1);
  assert.equal(startAnnotation("number", at, STYLE, 1, [first, { ...first, value: 4 }]).value, 5);
  assert.equal(nextNumber([]), 1);
});

test("dragging moves a shape's corner or adds a stroke point; a click draws nothing", () => {
  const rect = startAnnotation("rect", { x: 10, y: 10 }, STYLE, 1, []);
  assert.equal(isMeaningful(rect), false);
  const dragged = extendAnnotation(rect, { x: 40, y: 5 });
  assert.deepEqual(dragged.to, { x: 40, y: 5 });
  assert.equal(isMeaningful(dragged), true);
  assert.deepEqual(normalizedRect(dragged.from, dragged.to), { x: 10, y: 5, width: 30, height: 5 });

  const pen = startAnnotation("pen", { x: 0, y: 0 }, STYLE, 1, []);
  assert.equal(extendAnnotation(pen, { x: 0.4, y: 0.3 }), pen, "a point closer than a pixel is dropped");
  const stroke = extendAnnotation(pen, { x: 5, y: 0 });
  assert.equal(stroke.points.length, 2);
  assert.equal(isMeaningful(stroke), true);
  assert.equal(isMeaningful({ kind: "text", color: "#000000", size: 22, at: { x: 0, y: 0 }, text: "  " }), false);
});

test("an arrow's head sits at the end, grows with the line and never passes half the arrow", () => {
  const { tip, left, right, base } = arrowGeometry({ x: 0, y: 0 }, { x: 100, y: 0 }, 4);
  assert.deepEqual(tip, { x: 100, y: 0 });
  assert.deepEqual(base, { x: 84, y: 0 });
  assert.deepEqual([left, right], [{ x: 84, y: 8 }, { x: 84, y: -8 }]);
  assert.equal(arrowGeometry({ x: 0, y: 0 }, { x: 10, y: 0 }, 8).base.x, 5);
});

test("undo and redo step through the history; something new drops what was undone", () => {
  const a = { kind: "number", color: "#FF3B30", size: 14, at: { x: 0, y: 0 }, value: 1 };
  const b = { ...a, value: 2 };
  let history = addAnnotation(addAnnotation(EMPTY_HISTORY, a), b);
  history = undoAnnotation(history);
  assert.deepEqual(history.items, [a]);
  assert.deepEqual(redoAnnotation(history).items, [a, b]);
  assert.deepEqual(addAnnotation(history, b).future, []);
  assert.equal(undoAnnotation(EMPTY_HISTORY), EMPTY_HISTORY);
  assert.equal(redoAnnotation(EMPTY_HISTORY), EMPTY_HISTORY);
});

test("the saved colour and thickness come back, anything else falls back to red and medium", () => {
  const plain = { fill: "none", box: false, recent: [] };
  assert.deepEqual(normalizeAnnotationStyle({ color: "#0A84FF", level: 2 }), { color: "#0A84FF", level: 2, ...plain }, "a style saved before fills and custom colours still loads");
  assert.deepEqual(normalizeAnnotationStyle({ color: "pink", level: 7 }), { color: "#FF3B30", level: 1, ...plain });
  assert.deepEqual(normalizeAnnotationStyle(undefined), { color: "#FF3B30", level: 1, ...plain });
});

test("a picked colour, the fill, the text box and the recent colours are kept, broken values are dropped", () => {
  assert.deepEqual(
    normalizeAnnotationStyle({ color: "#12ab9f", level: 0, fill: "soft", box: true, recent: ["#12ab9f", "nope", "#12AB9F", 3, "#000001", "#000002", "#000003", "#000004", "#000005"] }),
    { color: "#12AB9F", level: 0, fill: "soft", box: true, recent: ["#12AB9F", "#000001", "#000002", "#000003", "#000004"] },
  );
  assert.equal(normalizeAnnotationStyle({ fill: "glitter" }).fill, "none");
  assert.equal(normalizeAnnotationStyle({ box: "yes" }).box, false);
});

test("only colours outside the preset row go into the recent list, newest first and at most five", () => {
  assert.deepEqual(rememberColor([], "#0A84FF"), [], "a preset colour already has its own swatch");
  assert.deepEqual(rememberColor(["#111111", "#222222"], "#222222"), ["#222222", "#111111"]);
  assert.deepEqual(rememberColor(["#000001", "#000002", "#000003", "#000004", "#000005"], "#abcdef"), ["#ABCDEF", "#000001", "#000002", "#000003", "#000004"]);
});

test("numbers and boxed text stay readable: dark text on light colours, white on dark ones", () => {
  assert.equal(textOn("#FFFFFF"), "#000000");
  assert.equal(textOn("#FFCC00"), "#000000");
  for (const dark of ["#FF3B30", "#FF9500", "#34C759", "#0A84FF", "#AF52DE", "#000000"]) assert.equal(textOn(dark), "#FFFFFF", `${dark} kept white text as before`);
  assert.equal(textOn("#C8F7C5"), "#000000");
});

test("the magnifier shows the middle half of its box at twice the size, centred where it was", () => {
  assert.deepEqual(magnifiedSource({ x: 100, y: 40, width: 200, height: 80 }), { x: 150, y: 60, width: 100, height: 40 });
  const lens = startAnnotation("magnify", { x: 10, y: 10 }, STYLE, 1, []);
  assert.equal(lens.kind, "magnify");
  assert.equal(isMeaningful(extendAnnotation(lens, { x: 12, y: 12 })), false, "a click without a drag draws no magnifier");
  assert.equal(isMeaningful(extendAnnotation(lens, { x: 80, y: 60 })), true);
});

test("a rectangle or ellipse starts with the chosen fill, other shapes never carry one", () => {
  const soft = { ...STYLE, fill: "soft" };
  assert.equal(startAnnotation("rect", { x: 1, y: 1 }, soft, 1, []).fill, "soft");
  assert.equal(startAnnotation("ellipse", { x: 1, y: 1 }, { ...STYLE, fill: "solid" }, 1, []).fill, "solid");
  assert.equal("fill" in startAnnotation("rect", { x: 1, y: 1 }, STYLE, 1, []), false);
  assert.equal("fill" in startAnnotation("arrow", { x: 1, y: 1 }, soft, 1, []), false);
});
