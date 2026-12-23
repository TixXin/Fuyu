import assert from "node:assert/strict";
import test from "node:test";
import { createHandledStore } from "../../../src/desktop/ui/features/messages/feed/handledStore.ts";
import { HANDLED_KEY } from "../../../src/desktop/ui/features/messages/feed/storage.ts";

function windows(count, initial) {
  const data = new Map(initial === undefined ? [] : [[HANDLED_KEY, JSON.stringify(initial)]]);
  const local = Array.from({ length: count }, () => new Map(data));
  const queue = [];
  const stores = local.map(() => createHandledStore());
  const as = (index, run) => {
    globalThis.window = {
      addEventListener() {}, removeEventListener() {},
      localStorage: {
        getItem: (key) => local[index].get(key) ?? null,
        setItem(key, value) {
          if (local[index].get(key) === value) return;
          local[index].set(key, value);
          queue.push({ from: index, key, newValue: value });
        },
      },
    };
    return run(stores[index]);
  };
  const settle = () => {
    let steps = 0;
    while (queue.length > 0) {
      assert.ok((steps += 1) < 50, "the windows keep answering each other");
      const event = queue.shift();
      local.forEach((view, index) => {
        if (index === event.from) return;
        view.set(event.key, event.newValue);
        as(index, (store) => store.follow(event));
      });
    }
  };
  return { as, settle, read: (index) => [...as(index, (store) => store.get())].sort() };
}

const present = new Set(["qq:1", "qq:2", "qq:3", "wechat:1"]);

test("what older versions saved still counts", () => {
  const view = windows(1, ["qq:1", 7, ""]);
  assert.deepEqual(view.read(0), ["qq:1"]);
});

test("a mark in one window reaches the others", () => {
  const view = windows(2, ["qq:1"]);
  view.as(0, (store) => store.mark(["qq:2"], present));
  view.settle();
  assert.deepEqual(view.read(1), ["qq:1", "qq:2"]);
});

test("two windows marking before they hear from each other keep both marks", () => {
  const view = windows(2, ["qq:1"]);
  view.as(0, (store) => store.mark(["qq:2"], present));
  view.as(1, (store) => store.mark(["wechat:1"], present));
  view.settle();
  assert.deepEqual(view.read(0), ["qq:1", "qq:2", "wechat:1"]);
  assert.deepEqual(view.read(1), ["qq:1", "qq:2", "wechat:1"]);
});

test("a message that left the list is dropped with the next mark", () => {
  const view = windows(1, ["qq:gone"]);
  view.as(0, (store) => store.mark(["qq:1"], present));
  assert.deepEqual(view.read(0), ["qq:1"]);
});

test("listeners hear a change once and nothing when the list stays the same", () => {
  const view = windows(1, []);
  let heard = 0;
  view.as(0, (store) => { store.subscribe(() => { heard += 1; }); store.mark(["qq:1"], present); store.mark(["qq:1"], present); });
  assert.equal(heard, 1);
});
