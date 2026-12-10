import assert from "node:assert/strict";
import test from "node:test";
import { parseTodoArchives, parseTodos } from "../../../src/desktop/ui/features/todos/normalize.ts";
import { recoverStartupFailure } from "../../../src/desktop/ui/lib/crash-report/recovery.ts";
import { SETTINGS_PRESETS_STORAGE_KEY, loadSettingPresets } from "../../../src/desktop/ui/lib/settings/storage.ts";

function withLocalStorage(entries, run) {
  const map = new Map(entries);
  const storage = {
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => map.set(key, String(value)),
    removeItem: (key) => map.delete(key),
  };
  const prev = Object.getOwnPropertyDescriptor(globalThis, "window");
  Object.defineProperty(globalThis, "window", { configurable: true, value: { localStorage: storage } });
  try {
    return run();
  } finally {
    if (prev) Object.defineProperty(globalThis, "window", prev);
    else delete globalThis.window;
  }
}

const fakeTranslations = {
  settings: {
    presets: {
      defaultName: (index) => `Preset ${index}`,
    },
  },
};

test("loadSettingPresets skips corrupted array entries instead of discarding valid presets", () => {
  const raw = JSON.stringify([null, 42, "bad", { id: "custom-1", name: "Ocean", settings: {} }]);
  const presets = withLocalStorage([[SETTINGS_PRESETS_STORAGE_KEY, raw]], () => loadSettingPresets(fakeTranslations));
  assert.equal(presets.length, 1);
  assert.equal(presets[0].id, "custom-1");
  assert.equal(presets[0].name, "Ocean");
});

test("parseTodos skips corrupted array entries instead of clearing valid todos", () => {
  const raw = JSON.stringify([null, 123, { id: "t1", title: "Buy milk" }]);
  const todos = parseTodos(raw);
  assert.equal(todos.length, 1);
  assert.equal(todos[0].title, "Buy milk");
});

test("parseTodoArchives skips corrupted archives and nested null todos", () => {
  const raw = JSON.stringify([
    null,
    "broken",
    { date: "2026-04-01", todos: [null, 99, { id: "t1", title: "Ship fix" }] },
  ]);
  const archives = parseTodoArchives(raw);
  assert.equal(archives.length, 1);
  assert.equal(archives[0].date, "2026-04-01");
  assert.equal(archives[0].todos.length, 1);
  assert.equal(archives[0].todos[0].title, "Ship fix");
});

test("recoverStartupFailure still renders fallback UI when i18n preloading rejects", async () => {
  const rendered = [];
  const shown = await recoverStartupFailure({
    outcome: { step: "fallback", retried: false, message: "chunk failed" },
    preload: () => Promise.reject(new Error("i18n chunk failed")),
    render: (failure) => rendered.push(failure),
  });
  assert.equal(shown, true);
  assert.deepEqual(rendered, [{ step: "fallback", retried: false, message: "chunk failed" }]);

  const skipped = [];
  const reloadShown = await recoverStartupFailure({
    outcome: { step: "reload", retried: false, message: "chunk failed" },
    preload: () => Promise.reject(new Error("should not run")),
    render: (failure) => skipped.push(failure),
  });
  assert.equal(reloadShown, false);
  assert.deepEqual(skipped, []);
});
