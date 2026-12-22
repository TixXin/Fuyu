import assert from "node:assert/strict";
import test from "node:test";
import { INITIAL_GAME_TUCK_STATE, nextGameTuckAction } from "../../../src/desktop/ui/windows/island/gameMode.ts";

const OUT = { mode: "collapsed", isTucked: false, autoTucked: false };
const OPEN = { mode: "expanded", isTucked: false, autoTucked: false };
const AUTO_TUCKED = { mode: "collapsed", isTucked: true, autoTucked: true };
const AUTO_PEEKING = { mode: "collapsed", isTucked: false, autoTucked: true };
const USER_TUCKED = { mode: "collapsed", isTucked: true, autoTucked: false };

function actions(...steps) {
  let state = INITIAL_GAME_TUCK_STATE;
  return steps.map(([tuck, island]) => {
    const next = nextGameTuckAction(state, { tuck, ...island });
    state = next.state;
    return next.action;
  });
}

test("collapsing the island while still in fullscreen re-tucks immediately and still reveals on exit", () => {
  assert.deepEqual(
    actions([true, OUT], [true, AUTO_TUCKED], [true, OPEN], [true, OUT], [true, AUTO_TUCKED], [false, AUTO_TUCKED]),
    ["tuck", "none", "none", "tuck", "none", "reveal"],
  );
});

test("leaving fullscreen before collapsing does not re-tuck the island", () => {
  assert.deepEqual(actions([true, OUT], [true, AUTO_TUCKED], [true, OPEN], [false, OPEN], [false, OUT]), ["tuck", "none", "none", "none", "none"]);
});

test("toggling expand and collapse when game auto-tuck is inactive never tucks", () => {
  assert.deepEqual(actions([false, OPEN], [false, OUT]), ["none", "none"]);
});

test("an island the user tucked stays tucked on exit unless they opened and collapsed it during fullscreen", () => {
  assert.deepEqual(actions([true, USER_TUCKED], [false, USER_TUCKED]), ["none", "none"]);
  assert.deepEqual(
    actions([true, USER_TUCKED], [true, OPEN], [true, OUT], [true, AUTO_TUCKED], [false, AUTO_TUCKED]),
    ["none", "none", "tuck", "none", "reveal"],
  );
});

test("an automatic tuck is remembered through a peek, so leaving fullscreen brings the island back", () => {
  assert.deepEqual(
    actions([true, OUT], [true, AUTO_TUCKED], [true, AUTO_PEEKING], [true, AUTO_TUCKED], [false, AUTO_TUCKED]),
    ["tuck", "none", "none", "none", "reveal"],
  );
  assert.deepEqual(actions([true, OUT], [true, AUTO_TUCKED], [true, AUTO_PEEKING], [false, AUTO_PEEKING]), ["tuck", "none", "none", "reveal"]);
});

test("an island the user brought out or tucked themselves during fullscreen is left alone", () => {
  assert.deepEqual(actions([true, OUT], [true, AUTO_TUCKED], [true, OUT], [false, OUT]), ["tuck", "none", "none", "none"]);
  assert.deepEqual(actions([true, OUT], [true, AUTO_TUCKED], [true, AUTO_PEEKING], [true, USER_TUCKED], [false, USER_TUCKED]), ["tuck", "none", "none", "none", "none"]);
});

test("entering fullscreen while expanded tucks immediately and reveals on exit", () => {
  assert.deepEqual(actions([false, OPEN], [true, OPEN], [true, AUTO_TUCKED], [false, AUTO_TUCKED]), ["none", "tuck", "none", "reveal"]);
});
