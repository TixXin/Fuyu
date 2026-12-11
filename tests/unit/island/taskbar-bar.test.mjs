import assert from "node:assert/strict";
import test from "node:test";
import { taskbarBarMode, taskbarBarStays } from "../../../src/desktop/ui/windows/island/taskbarBar.ts";

const placed = { placed: true, lift: 36 };

test("the bar stays on the taskbar under an open panel only when the panel rises above it", () => {
  assert.equal(taskbarBarStays(placed, true), true);
  assert.equal(taskbarBarStays({ placed: true, lift: 0 }, true), false);
  assert.equal(taskbarBarStays({ placed: false, lift: 36 }, true), false);
  assert.equal(taskbarBarStays(placed, false), false);
});

test("a bar that stays visible keeps its collapsed content while the panel is open", () => {
  assert.equal(taskbarBarMode("expanded", true), "collapsed");
  assert.equal(taskbarBarMode("collapsed", true), "collapsed");
});

test("an island off the taskbar shows the bar content only when collapsed", () => {
  assert.equal(taskbarBarMode("expanded", false), "expanded");
  assert.equal(taskbarBarMode("collapsed", false), "collapsed");
});
