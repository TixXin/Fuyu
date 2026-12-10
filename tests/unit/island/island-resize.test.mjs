import assert from "node:assert/strict";
import test from "node:test";
import {
  collapsedDetents,
  heightDetents,
  notchWingDetents,
  panelPresets,
  snap,
  snapPreset,
  widthDetents,
} from "../../../src/desktop/ui/windows/island/resize/detents.ts";
import { cursorForHandle, zoneAt } from "../../../src/desktop/ui/windows/island/resize/zones.ts";
import { shouldOpenResizeContextMenu } from "../../../src/desktop/ui/windows/island/resize/contextMenu.ts";

const width = { min: 480, max: 1600 };
const height = { min: 240, max: 800 };

test("width detents stay inside the limits, keep the page default and drop near duplicates", () => {
  const detents = widthDetents(800, width);
  assert.deepEqual(detents.map((detent) => detent.value), [480, 640, 800, 1040, 1600]);
  assert.equal(detents.find((detent) => detent.id === "default").value, 800);

  const narrowScreen = widthDetents(620, { min: 480, max: 650 });
  assert.deepEqual(narrowScreen.map((detent) => [detent.id, detent.value]), [["min", 480], ["default", 620]]);
  for (const detent of widthDetents(560, { min: 480, max: 700 })) assert.ok(detent.value >= 480 && detent.value <= 700);
});

test("height and collapsed detents never leave their ranges", () => {
  assert.deepEqual(heightDetents(386, { min: 240, max: 500 }).map((detent) => detent.value), [240, 386, 500]);
  assert.deepEqual(collapsedDetents({ min: -60, max: 180 }).map((detent) => detent.value), [-60, 0, 60, 120, 180]);
});

test("notch wing detents cover the 100 to 170 range of the side-width setting", () => {
  assert.deepEqual(notchWingDetents(100, { min: 100, max: 170 }).map((detent) => [detent.id, detent.value]), [["default", 100], ["plus60", 130], ["max", 170]]);
  assert.deepEqual(notchWingDetents(100, { min: 100, max: 120 }).map((detent) => detent.value), [100, 120]);
});

test("snapping pulls a value onto the nearest detent only within the radius", () => {
  const detents = widthDetents(800, width);
  assert.deepEqual(snap(806, detents), { value: 800, detent: "default" });
  assert.deepEqual(snap(815, detents), { value: 815, detent: null });
  assert.deepEqual(snap(645, detents), { value: 640, detent: "compact" });
});

test("presets snap both sides at once and fit small screens", () => {
  const presets = panelPresets({ width: 800, height: 386 }, width, height);
  assert.deepEqual(presets.map((preset) => preset.id), ["compact", "default", "large"]);
  assert.equal(snapPreset(1050, 548, presets)?.id, "large");
  assert.equal(snapPreset(1100, 548, presets), null);

  const small = panelPresets({ width: 800, height: 386 }, { min: 480, max: 700 }, { min: 240, max: 420 });
  assert.deepEqual(small.find((preset) => preset.id === "large"), { id: "large", width: 700, height: 420 });
  assert.deepEqual(small.find((preset) => preset.id === "default"), { id: "default", width: 700, height: 386 });
});

test("panel zones keep the grab, the knobs and the edges apart", () => {
  const at = (x, y, flipped = false) => zoneAt(x, y, 800, 400, true, flipped);
  assert.deepEqual(at(400, 390), { near: ["grab"], edge: null });
  assert.equal(at(400, 396).edge, null, "the bottom edge leaves the middle to the grab");
  assert.equal(at(200, 396).edge, "b");
  assert.equal(at(4, 200).edge, "l");
  assert.equal(at(796, 200).edge, "r");
  assert.equal(at(4, 390).edge, null, "the corner belongs to the knob, not the side edge");
  assert.ok(at(20, 380).near.includes("knob-l"));
  assert.ok(at(780, 380).near.includes("knob-r"));
  assert.deepEqual(at(400, 200), { near: [], edge: null }, "the middle of the panel is never a resize zone");
  assert.equal(at(200, 4, true).edge, "b", "a bottom-docked panel grows from its top");
  assert.deepEqual(at(400, 380, true), { near: [], edge: null });
});

test("bar zones only offer the two ends", () => {
  const at = (x) => zoneAt(x, 19, 340, 38, false, false);
  assert.deepEqual(at(20), { near: ["cap-l"], edge: null });
  assert.deepEqual(at(4), { near: ["cap-l"], edge: "l" });
  assert.deepEqual(at(336), { near: ["cap-r"], edge: "r" });
  assert.deepEqual(at(170), { near: [], edge: null });
  assert.deepEqual(zoneAt(170, 80, 340, 38, false, false), { near: [], edge: null });
});

function fakeNode(tag, { classes = [], attrs = {}, parent = null } = {}) {
  const classSet = new Set(classes);
  const matchesOne = (part) => {
    const trimmed = part.trim();
    if (trimmed === ".island__header") return classSet.has("island__header");
    if (trimmed === "button:not(.island__collapse-target)") {
      return tag === "button" && !classSet.has("island__collapse-target");
    }
    if (/^[a-z]+$/.test(trimmed)) return tag === trimmed;
    const attrEq = /^\[([a-z-]+)='([^']+)'\]$/.exec(trimmed);
    if (attrEq) return attrs[attrEq[1]] === attrEq[2];
    const attrHas = /^\[([a-z-]+)\]$/.exec(trimmed);
    if (attrHas) return attrHas[1] in attrs;
    return false;
  };
  const node = {
    parentElement: parent,
    closest(selector) {
      const parts = selector.split(",");
      for (let cursor = node; cursor; cursor = cursor.parentElement) {
        if (parts.some((part) => cursor.matchesPart(part))) return cursor;
      }
      return null;
    },
    matchesPart: matchesOne,
  };
  return node;
}

test("resize context menu opens on blank header areas and skips header controls", () => {
  const header = fakeNode("header", { classes: ["island__header"] });
  const collapseTarget = fakeNode("button", { classes: ["island__collapse-target"], parent: header });
  const titleSpan = fakeNode("span", { parent: fakeNode("div", { classes: ["island__title"], parent: header }) });
  const titleTextNode = { parentElement: titleSpan };
  const screenshotBtn = fakeNode("button", {
    classes: ["icon-button", "island-screenshot-button"],
    attrs: { "aria-haspopup": "menu" },
    parent: header,
  });
  const screenshotSvg = fakeNode("svg", { parent: screenshotBtn });
  const tabBtn = fakeNode("button", { classes: ["dot-button"], parent: header });
  const customMenuHost = fakeNode("div", { attrs: { "data-contextmenu": "true" }, parent: header });
  const bodyArea = fakeNode("div");

  assert.equal(shouldOpenResizeContextMenu(collapseTarget, false), true);
  assert.equal(shouldOpenResizeContextMenu(header, false), true);
  assert.equal(shouldOpenResizeContextMenu(titleTextNode, false), true);
  assert.equal(shouldOpenResizeContextMenu(screenshotBtn, false), false);
  assert.equal(shouldOpenResizeContextMenu(screenshotSvg, false), false);
  assert.equal(shouldOpenResizeContextMenu(tabBtn, false), false);
  assert.equal(shouldOpenResizeContextMenu(customMenuHost, false), false);
  assert.equal(shouldOpenResizeContextMenu(bodyArea, false), false);
  assert.equal(shouldOpenResizeContextMenu(collapseTarget, true), false);
});

test("handle cursors map each handle cleanly and flip corners on the bottom edge", () => {
  assert.equal(cursorForHandle("edge-l", false), "ew-resize");
  assert.equal(cursorForHandle("edge-r", false), "ew-resize");
  assert.equal(cursorForHandle("edge-b", false), "ns-resize");
  assert.equal(cursorForHandle("grab", false), "move");
  assert.equal(cursorForHandle("knob-l", false), "nesw-resize");
  assert.equal(cursorForHandle("knob-r", false), "nwse-resize");
  assert.equal(cursorForHandle("knob-l", true), "nwse-resize");
  assert.equal(cursorForHandle("knob-r", true), "nesw-resize");
  assert.equal(cursorForHandle("bead-bl", true), "nwse-resize");
  assert.equal(cursorForHandle("bead-br", true), "nesw-resize");
});
