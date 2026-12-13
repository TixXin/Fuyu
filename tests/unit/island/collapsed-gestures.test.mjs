import assert from "node:assert/strict";
import test from "node:test";
import {
  createWheelGestureThrottle,
  dispatchCollapsedGesture,
  WHEEL_GESTURE_THROTTLE_MS,
} from "../../../src/desktop/ui/lib/collapsed-gestures/dispatch.ts";
import {
  COLLAPSED_GESTURES_KEY,
  loadCollapsedGestures,
  saveCollapsedGestures,
  updateCollapsedGesture,
} from "../../../src/desktop/ui/lib/collapsed-gestures/storage.ts";
import {
  DEFAULT_COLLAPSED_GESTURES,
  formatPluginGestureAction,
  normalizeCollapsedGestureBindings,
  parsePluginGestureAction,
} from "../../../src/desktop/ui/lib/collapsed-gestures/types.ts";

function installFakeStorage() {
  const store = new Map();
  const storage = {
    getItem: (key) => (store.has(key) ? store.get(key) : null),
    setItem: (key, value) => {
      store.set(key, String(value));
    },
    removeItem: (key) => {
      store.delete(key);
    },
    clear: () => store.clear(),
  };
  globalThis.localStorage = storage;
  globalThis.window = { localStorage: storage };
  return store;
}

test("gesture preferences default to none and normalize malformed values safely", () => {
  assert.deepEqual(normalizeCollapsedGestureBindings(undefined), DEFAULT_COLLAPSED_GESTURES);
  assert.deepEqual(
    normalizeCollapsedGestureBindings({
      doubleClick: "toggle-expand",
      middleClick: "command:@alice/demo:ping",
      wheelUp: "command:bad-no-colon",
      wheelDown: "unknown-builtin",
    }),
    {
      doubleClick: "toggle-expand",
      middleClick: "command:@alice/demo:ping",
      wheelUp: "none",
      wheelDown: "none",
    },
  );
  assert.deepEqual(parsePluginGestureAction("command:@a/b:run:nested"), {
    pluginId: "@a/b",
    commandId: "run:nested",
  });
  assert.equal(parsePluginGestureAction("command::empty"), null);
  assert.equal(formatPluginGestureAction("@a/b", "go"), "command:@a/b:go");
});

test("gesture storage persists and updates individual slots cleanly", () => {
  const store = installFakeStorage();
  assert.deepEqual(loadCollapsedGestures(), DEFAULT_COLLAPSED_GESTURES);

  const saved = saveCollapsedGestures({
    doubleClick: "media-play-pause",
    middleClick: "screenshot",
    wheelUp: "volume-up",
    wheelDown: "volume-down",
  });
  assert.equal(saved.doubleClick, "media-play-pause");
  assert.ok(store.has(COLLAPSED_GESTURES_KEY));
  assert.deepEqual(loadCollapsedGestures(), saved);

  const updated = updateCollapsedGesture("middleClick", "command:@fuyu/weather:refresh");
  assert.equal(updated.middleClick, "command:@fuyu/weather:refresh");
  assert.equal(updated.wheelUp, "volume-up");
});

test("wheel gesture throttle ignores tiny jitter and rate-limits rapid trackpad events", () => {
  const throttle = createWheelGestureThrottle(WHEEL_GESTURE_THROTTLE_MS);
  assert.equal(throttle.consume(1.5, 1000), null);
  assert.equal(throttle.consume(-2, 1010), null);

  assert.equal(throttle.consume(-24, 1020), "wheelUp");
  assert.equal(throttle.consume(-24, 1100), null);
  assert.equal(throttle.consume(30, 1200), null);
  assert.equal(throttle.consume(30, 1020 + WHEEL_GESTURE_THROTTLE_MS), "wheelDown");

  throttle.reset();
  assert.equal(throttle.consume(-10, 1250), "wheelUp");
});

test("gesture dispatcher executes built-in actions, forwards plugin commands, and skips none", async () => {
  const calls = [];
  const executor = {
    toggleExpand: () => { calls.push("toggle-expand"); },
    mediaPlayPause: () => { calls.push("media-play-pause"); },
    mediaPrevious: () => { calls.push("media-previous"); },
    mediaNext: () => { calls.push("media-next"); },
    openSearch: () => { calls.push("open-search"); },
    screenshot: () => { calls.push("screenshot"); },
    volumeUp: () => { calls.push("volume-up"); },
    volumeDown: () => { calls.push("volume-down"); },
    runPluginCommand: (pluginId, commandId) => { calls.push(`plugin:${pluginId}:${commandId}`); },
  };

  assert.equal(await dispatchCollapsedGesture("none", executor), false);
  assert.deepEqual(calls, []);

  assert.equal(await dispatchCollapsedGesture("toggle-expand", executor), true);
  assert.equal(await dispatchCollapsedGesture("media-play-pause", executor), true);
  assert.equal(await dispatchCollapsedGesture("media-previous", executor), true);
  assert.equal(await dispatchCollapsedGesture("media-next", executor), true);
  assert.equal(await dispatchCollapsedGesture("open-search", executor), true);
  assert.equal(await dispatchCollapsedGesture("screenshot", executor), true);
  assert.equal(await dispatchCollapsedGesture("volume-up", executor), true);
  assert.equal(await dispatchCollapsedGesture("volume-down", executor), true);
  assert.equal(await dispatchCollapsedGesture("command:@alice/demo:quick-run", executor), true);

  assert.deepEqual(calls, [
    "toggle-expand",
    "media-play-pause",
    "media-previous",
    "media-next",
    "open-search",
    "screenshot",
    "volume-up",
    "volume-down",
    "plugin:@alice/demo:quick-run",
  ]);
});
