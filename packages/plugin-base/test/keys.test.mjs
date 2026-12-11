import assert from "node:assert/strict";
import { test } from "node:test";
import { createLoader, createSlots } from "@fuyu/plugin-base/client";
import { isReservedCombo, matchesKeyCombo, parseKeyCombo } from "../src/keys.mjs";

function fakeWindow() {
  const listeners = new Map();
  return {
    listeners,
    addEventListener(type, listener, capture) {
      assert.equal(capture, true);
      listeners.set(type, listener);
    },
    removeEventListener(type, listener) {
      if (listeners.get(type) === listener) listeners.delete(type);
    },
  };
}

const doc = { body: { nodeType: 1 }, documentElement: { nodeType: 1 } };
doc.body.ownerDocument = doc;
doc.documentElement.ownerDocument = doc;

function element(plugin, { typing = false } = {}) {
  const slot = plugin ? { getAttribute: (name) => (name === "data-plugin" ? plugin : null) } : null;
  return {
    nodeType: 1,
    ownerDocument: doc,
    isConnected: true,
    closest(selector) {
      if (selector.startsWith(".plugin-slot")) return slot;
      return typing ? this : null;
    },
  };
}

function keydown(target, init) {
  const event = { target, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, isComposing: false, defaultPrevented: false, stopped: false, ...init };
  event.preventDefault = () => {
    event.defaultPrevented = true;
  };
  event.stopPropagation = () => {
    event.stopped = true;
  };
  return event;
}

async function withPlugins(apply) {
  const fake = fakeWindow();
  const previous = globalThis.window;
  globalThis.window = fake;
  const modules = Object.fromEntries(Object.entries(apply).map(([name, run]) => [`${name}/island.js`, { default: run }]));
  const loader = createLoader({
    registry: createSlots({}),
    base: "fuyu-plugin://localhost",
    importModule: async (url) => modules[new URL(url).pathname.slice(1)],
    checkFile: async () => {},
  });
  await loader.sync(Object.keys(apply).map((name) => ({ id: `${name}#1`, plugin: name, window: "main", path: `${name}/island.js`, version: "1" })));
  return {
    fake,
    loader,
    press: (target, init) => {
      const event = keydown(target, init);
      fake.listeners.get("keydown")?.(event);
      return event;
    },
    restore: () => {
      globalThis.window = previous;
    },
  };
}

test("a shortcut fires only while focus is inside the plugin's own slot, and goes away with the plugin", async () => {
  const hits = [];
  const run = await withPlugins({
    "@a/notes": (ctx) => ctx.keys.bind("Ctrl+K", () => hits.push("notes")),
    "@b/other": (ctx) => ctx.keys.bind("Ctrl+K", () => hits.push("other")),
  });
  try {
    const inNotes = run.press(element("@a/notes"), { code: "KeyK", key: "k", ctrlKey: true });
    run.press(element(null), { code: "KeyK", key: "k", ctrlKey: true });
    run.press(element("@b/other"), { code: "KeyK", key: "k", ctrlKey: true });
    assert.deepEqual(hits, ["notes", "other"]);
    assert.equal(inNotes.defaultPrevented && inNotes.stopped, true);
    await run.loader.sync([]);
    assert.equal(run.fake.listeners.size, 0);
  } finally {
    run.restore();
  }
});

test("after a click inside the slot, keys on the page body still reach it; a click elsewhere ends that", async () => {
  const hits = [];
  const run = await withPlugins({ "@a/notes": (ctx) => ctx.keys.bind("Shift+Enter", () => hits.push("send")) });
  try {
    run.fake.listeners.get("pointerdown")({ target: element("@a/notes") });
    run.press(doc.body, { code: "Enter", key: "Enter", shiftKey: true });
    run.fake.listeners.get("pointerdown")({ target: element(null) });
    run.press(doc.body, { code: "Enter", key: "Enter", shiftKey: true });
    assert.deepEqual(hits, ["send"]);
  } finally {
    run.restore();
  }
});

test("typing in a field skips the shortcut unless inInputs, IME composition always skips, and false lets the key through", async () => {
  const hits = [];
  const run = await withPlugins({
    "@a/notes": (ctx) => {
      ctx.keys.bind("Alt+S", () => hits.push("plain"));
      ctx.keys.bind("Shift+Enter", () => hits.push("field"), { inInputs: true });
      ctx.keys.bind("F2", () => false);
    },
  });
  try {
    const field = element("@a/notes", { typing: true });
    run.press(field, { code: "KeyS", key: "ß", altKey: true });
    run.press(field, { code: "Enter", key: "Enter", shiftKey: true });
    run.press(field, { code: "Enter", key: "Enter", shiftKey: true, isComposing: true });
    const passed = run.press(element("@a/notes"), { code: "F2", key: "F2" });
    run.press(element("@a/notes"), { code: "KeyS", key: "ß", altKey: true });
    assert.deepEqual(hits, ["field", "plain"]);
    assert.equal(passed.defaultPrevented, false);
  } finally {
    run.restore();
  }
});

test("the island's own keys are refused on every platform, and unreadable combos say so", async () => {
  const errors = [];
  const run = await withPlugins({
    "@a/notes": (ctx) => {
      for (const combo of ["Escape", "Cmd+,", "Ctrl+,", "Alt+3", "Ctrl+Shift+Tab", "Mod+Mod+K", "Hyper+K", ""]) {
        try {
          ctx.keys.bind(combo, () => {});
        } catch (error) {
          errors.push([combo, error.code]);
        }
      }
      ctx.keys.bind("Shift+Escape", () => {});
    },
  });
  run.restore();
  assert.deepEqual(errors, [
    ["Escape", "reserved"],
    ["Cmd+,", "reserved"],
    ["Ctrl+,", "reserved"],
    ["Alt+3", "reserved"],
    ["Ctrl+Shift+Tab", "reserved"],
    ["Mod+Mod+K", "bad-combo"],
    ["Hyper+K", "bad-combo"],
    ["", "bad-combo"],
  ]);
});

test("Mod means Cmd on macOS and Ctrl elsewhere, and letters match by key position", () => {
  const save = parseKeyCombo("mod+s");
  assert.equal(matchesKeyCombo(save, { code: "KeyS", key: "s", metaKey: true }, true), true);
  assert.equal(matchesKeyCombo(save, { code: "KeyS", key: "s", ctrlKey: true }, true), false);
  assert.equal(matchesKeyCombo(save, { code: "KeyS", key: "ы", ctrlKey: true }, false), true);
  assert.equal(matchesKeyCombo(parseKeyCombo("Mod+="), { code: "Equal", key: "=", ctrlKey: true }, false), true);
  assert.equal(isReservedCombo(parseKeyCombo("Meta+Tab")), false);
});
