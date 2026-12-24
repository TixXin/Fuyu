import assert from "node:assert/strict";
import test from "node:test";
import { fitTaskbar, FREE_FIT, holdTaskbarRoom, TASKBAR_BAR_FLOOR, TASKBAR_ROOM_SLACK } from "../../../src/desktop/ui/windows/island/taskbarRoom.ts";

const icon = (fit) => fit.iconNeed !== null;

test("off the taskbar, or before the room is known, the island keeps its own width", () => {
  assert.equal(fitTaskbar(FREE_FIT, null, 300), FREE_FIT);
  assert.deepEqual(fitTaskbar({ room: 96, iconNeed: 160 }, null, 300), FREE_FIT);
});

test("the bar shrinks to the room first and turns into the icon only when that is too short", () => {
  assert.equal(icon(fitTaskbar(FREE_FIT, 400, 300)), false);
  const squeezed = fitTaskbar(FREE_FIT, 200, 300);
  assert.equal(icon(squeezed), false);
  assert.ok(squeezed.room <= 200 && squeezed.room > 184);
  assert.equal(icon(fitTaskbar(FREE_FIT, 90, 300)), true);
  assert.equal(icon(fitTaskbar(FREE_FIT, 90, 80)), false);
});

test("room that wobbles around the limit does not switch the island back and forth", () => {
  let fit = fitTaskbar(FREE_FIT, TASKBAR_BAR_FLOOR - 4, 300);
  assert.equal(icon(fit), true);
  for (const offset of [2, -3, 8, -8, TASKBAR_ROOM_SLACK - 1, -1]) {
    fit = fitTaskbar(fit, TASKBAR_BAR_FLOOR + offset, 300);
    assert.equal(icon(fit), true, `room ${TASKBAR_BAR_FLOOR + offset}`);
  }
  fit = fitTaskbar(fit, TASKBAR_BAR_FLOOR + TASKBAR_ROOM_SLACK, 300);
  assert.equal(icon(fit), false);
  assert.ok(fit.room >= TASKBAR_BAR_FLOOR);
  assert.equal(icon(fitTaskbar(fit, TASKBAR_BAR_FLOOR, 300)), false);
});

test("the width never passes the room and only grows back in clear steps", () => {
  assert.ok(holdTaskbarRoom(null, 203) <= 203);
  assert.ok(holdTaskbarRoom(200, 199) <= 199);
  assert.equal(holdTaskbarRoom(200, 215), 200);
  assert.ok(holdTaskbarRoom(200, 240) > 200);
  assert.equal(holdTaskbarRoom(640, 2000), 640);
  assert.equal(holdTaskbarRoom(632, 2000), 640);
});

test("a fit that did not change is the same object, so nothing renders again", () => {
  const fit = fitTaskbar(FREE_FIT, 200, 300);
  assert.equal(fitTaskbar(fit, 205, 300), fit);
});
