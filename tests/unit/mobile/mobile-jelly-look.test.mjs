import assert from "node:assert/strict";
import test from "node:test";
import { composePixelJellyfish } from "../../../packages/jellyfish-pixel/src/pixelCompose.ts";
import { PIXEL_GRIDS } from "../../../packages/jellyfish-pixel/src/pixelGrids.ts";
import { stillPose } from "../../../packages/jellyfish-pixel/src/pixelPoses.ts";
import { PIXEL_STYLES } from "../../../packages/jellyfish-pixel/src/pixelStyles.ts";
import { pixelTones } from "../../../packages/jellyfish-pixel/src/pixelTones.ts";
import { JELLYFISH_STYLES } from "../../../packages/plugin-services/src/index.mjs";
import { hexRgb, JELLY_LOOKS, JELLY_STYLES, pixelPaths, readJellyLook, readJellyStyle, shownStyle } from "../../../src/mobile/src/ui/jelly/jellyLook.ts";

test("the phone offers following the computer, the vector look and every pixel look the desktop has", () => {
  assert.deepEqual([...JELLY_STYLES].sort(), ["vector", ...Object.keys(PIXEL_STYLES)].sort());
  assert.deepEqual([...JELLY_STYLES].sort(), [...JELLYFISH_STYLES].sort(), "every look the computer can report is one the phone can draw");
  assert.deepEqual(JELLY_LOOKS, ["desktop", ...JELLY_STYLES]);
});

test("a stored choice is read back, anything else follows the computer", () => {
  for (const look of JELLY_LOOKS) assert.equal(readJellyLook(look), look);
  for (const bad of [null, undefined, "", "pixel", 3, { look: "flat" }]) assert.equal(readJellyLook(bad), "desktop");
});

test("a look from the computer the phone does not know is drawn as vector", () => {
  assert.equal(readJellyStyle("neon"), "neon");
  for (const bad of [null, "desktop", "glitter"]) assert.equal(readJellyStyle(bad), "vector");
});

test("following the computer shows its look, any other choice shows itself", () => {
  assert.equal(shownStyle("desktop", "chunky"), "chunky");
  assert.equal(shownStyle("mono", "chunky"), "mono");
  assert.equal(shownStyle("vector", "neon"), "vector");
});

test("hex colours turn into rgb", () => {
  assert.deepEqual(hexRgb("#f6e3d3"), [246, 227, 211]);
  assert.deepEqual(hexRgb("1d1b22"), [29, 27, 34]);
});

test("the svg paths cover exactly the visible cells of the pixel buffer", () => {
  for (const [look, spec] of Object.entries(PIXEL_STYLES)) {
    const grid = PIXEL_GRIDS[spec.grids[0]];
    const buffer = composePixelJellyfish(grid, spec.paint, stillPose("waiting"), pixelTones(spec.paint, [255, 205, 60], false, false));
    const painted = new Map();
    for (let y = 0; y < buffer.height; y += 1) {
      for (let x = 0; x < buffer.width; x += 1) {
        const i = (y * buffer.width + x) * 4;
        if (buffer.data[i + 3]) painted.set(`${x},${y}`, `rgb(${buffer.data[i]},${buffer.data[i + 1]},${buffer.data[i + 2]})|${buffer.data[i + 3] / 255}`);
      }
    }
    const covered = new Map();
    for (const path of pixelPaths(buffer)) {
      for (const [, x, y, run] of path.d.matchAll(/M(\d+) (\d+)h(\d+)v1h-\3z/g)) {
        for (let dx = 0; dx < Number(run); dx += 1) {
          const cell = `${Number(x) + dx},${y}`;
          assert.ok(!covered.has(cell), `${look} ${cell} drawn twice`);
          covered.set(cell, `${path.fill}|${path.opacity}`);
        }
      }
    }
    assert.ok(painted.size > 20, look);
    assert.deepEqual(covered, painted, look);
  }
});
