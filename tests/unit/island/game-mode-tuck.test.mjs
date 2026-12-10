import assert from "node:assert/strict";
import test from "node:test";
import { INITIAL_GAME_TUCK_STATE, nextGameTuckAction } from "../../../src/desktop/ui/windows/island/gameMode.ts";

function step(state, input) {
  return nextGameTuckAction(state, input);
}

test("collapsing the island while still in fullscreen re-tucks immediately and still reveals on exit", () => {
  const enter = step(INITIAL_GAME_TUCK_STATE, { tuck: true, mode: "collapsed", isTucked: false });
  assert.equal(enter.action, "tuck");
  assert.equal(enter.state.tuckedByGame, true);

  const tucked = step(enter.state, { tuck: true, mode: "collapsed", isTucked: true });
  assert.equal(tucked.action, "none");
  assert.equal(tucked.state.tuckedByGame, true);

  const opened = step(tucked.state, { tuck: true, mode: "expanded", isTucked: false });
  assert.equal(opened.action, "none");
  assert.equal(opened.state.tuckedByGame, false);

  const collapsed = step(opened.state, { tuck: true, mode: "collapsed", isTucked: false });
  assert.equal(collapsed.action, "tuck");
  assert.equal(collapsed.state.tuckedByGame, true);

  const reTucked = step(collapsed.state, { tuck: true, mode: "collapsed", isTucked: true });
  assert.equal(reTucked.action, "none");
  assert.equal(reTucked.state.tuckedByGame, true);

  const exited = step(reTucked.state, { tuck: false, mode: "collapsed", isTucked: true });
  assert.equal(exited.action, "reveal");
  assert.equal(exited.state.tuckedByGame, false);
});

test("leaving fullscreen before collapsing does not re-tuck the island", () => {
  const enter = step(INITIAL_GAME_TUCK_STATE, { tuck: true, mode: "collapsed", isTucked: false });
  const tucked = step(enter.state, { tuck: true, mode: "collapsed", isTucked: true });
  const opened = step(tucked.state, { tuck: true, mode: "expanded", isTucked: false });

  const leftFullscreen = step(opened.state, { tuck: false, mode: "expanded", isTucked: false });
  assert.equal(leftFullscreen.action, "none");
  assert.equal(leftFullscreen.state.tuckedByGame, false);

  const collapsedAfterExit = step(leftFullscreen.state, { tuck: false, mode: "collapsed", isTucked: false });
  assert.equal(collapsedAfterExit.action, "none");
  assert.equal(collapsedAfterExit.state.tuckedByGame, false);
});

test("toggling expand and collapse when game auto-tuck is inactive never tucks", () => {
  const opened = step(INITIAL_GAME_TUCK_STATE, { tuck: false, mode: "expanded", isTucked: false });
  assert.equal(opened.action, "none");

  const collapsed = step(opened.state, { tuck: false, mode: "collapsed", isTucked: false });
  assert.equal(collapsed.action, "none");
});

test("pre-existing idle tuck is preserved on exit unless the user opened and collapsed during fullscreen", () => {
  const enterAlreadyTucked = step(INITIAL_GAME_TUCK_STATE, { tuck: true, mode: "collapsed", isTucked: true });
  assert.equal(enterAlreadyTucked.action, "none");
  assert.equal(enterAlreadyTucked.state.tuckedByGame, false);

  const exitWithoutOpen = step(enterAlreadyTucked.state, { tuck: false, mode: "collapsed", isTucked: true });
  assert.equal(exitWithoutOpen.action, "none");

  const opened = step(enterAlreadyTucked.state, { tuck: true, mode: "expanded", isTucked: false });
  const collapsed = step(opened.state, { tuck: true, mode: "collapsed", isTucked: false });
  assert.equal(collapsed.action, "tuck");
  assert.equal(collapsed.state.tuckedByGame, true);

  const settled = step(collapsed.state, { tuck: true, mode: "collapsed", isTucked: true });
  const exitAfterCycle = step(settled.state, { tuck: false, mode: "collapsed", isTucked: true });
  assert.equal(exitAfterCycle.action, "reveal");
});

test("peeking or revealing while staying collapsed does not bounce straight back to tuck", () => {
  const enter = step(INITIAL_GAME_TUCK_STATE, { tuck: true, mode: "collapsed", isTucked: false });
  const tucked = step(enter.state, { tuck: true, mode: "collapsed", isTucked: true });

  const peeked = step(tucked.state, { tuck: true, mode: "collapsed", isTucked: false });
  assert.equal(peeked.action, "none");
  assert.equal(peeked.state.tuckedByGame, false);
});

test("entering fullscreen while expanded tucks immediately and reveals on exit", () => {
  const expanded = step(INITIAL_GAME_TUCK_STATE, { tuck: false, mode: "expanded", isTucked: false });
  const enter = step(expanded.state, { tuck: true, mode: "expanded", isTucked: false });
  assert.equal(enter.action, "tuck");
  assert.equal(enter.state.tuckedByGame, true);

  const tucked = step(enter.state, { tuck: true, mode: "collapsed", isTucked: true });
  const exited = step(tucked.state, { tuck: false, mode: "collapsed", isTucked: true });
  assert.equal(exited.action, "reveal");
});
