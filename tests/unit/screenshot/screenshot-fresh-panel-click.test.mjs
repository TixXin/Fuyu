import assert from "node:assert/strict";
import test from "node:test";
import { FRESH_PANEL_CLICK_MS, panelShownSince, pressedAsPanelOpened } from "../../../src/desktop/ui/features/screenshot/freshPanelClick.ts";

test("a press that lands as the island panel opens does not start a screenshot", () => {
  assert.equal(pressedAsPanelOpened(1000, 1000), true);
  assert.equal(pressedAsPanelOpened(1000, 1000 + FRESH_PANEL_CLICK_MS - 1), true);
});

test("a press made after the panel settled, or with no expansion seen, starts the screenshot", () => {
  assert.equal(pressedAsPanelOpened(1000, 1000 + FRESH_PANEL_CLICK_MS), false);
  assert.equal(pressedAsPanelOpened(null, 1000), false);
  assert.equal(pressedAsPanelOpened(1000, null), false);
  assert.equal(pressedAsPanelOpened(2000, 1000), false, "a press before the panel opened again is not this opening");
});

test("the panel counts as shown when it stops being aria-hidden", () => {
  const observers = [];
  globalThis.MutationObserver = class {
    constructor(callback) {
      this.callback = callback;
      this.connected = false;
      observers.push(this);
    }
    observe(target, options) {
      this.connected = true;
      assert.deepEqual(options.attributeFilter, ["aria-hidden"]);
    }
    disconnect() {
      this.connected = false;
    }
  };
  try {
    const attributes = { "aria-hidden": "true" };
    const panel = { getAttribute: (name) => attributes[name] ?? null };
    const shown = [];
    let clock = 10;
    const stop = panelShownSince(panel, () => clock, (at) => shown.push(at));
    observers[0].callback([]);
    assert.deepEqual(shown, []);
    attributes["aria-hidden"] = "false";
    clock = 42;
    observers[0].callback([]);
    assert.deepEqual(shown, [42]);
    stop();
    assert.equal(observers[0].connected, false);
    assert.doesNotThrow(() => panelShownSince(null, () => 0, () => {})());
  } finally {
    delete globalThis.MutationObserver;
  }
});

test("a button mounted into a panel that is already open guards clicks from its mount time", () => {
  globalThis.MutationObserver = class {
    observe() {}
    disconnect() {}
  };
  try {
    const panel = { getAttribute: (name) => (name === "aria-hidden" ? "false" : null) };
    const shown = [];
    const stop = panelShownSince(panel, () => 77, (at) => shown.push(at));
    assert.deepEqual(shown, [77]);
    assert.equal(pressedAsPanelOpened(shown[0], 77 + FRESH_PANEL_CLICK_MS - 1), true);
    stop();
  } finally {
    delete globalThis.MutationObserver;
  }
});
