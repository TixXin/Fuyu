import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { bindDocumentLocale, createLoader, createLocaleStore, createPluginLocaleClient, createSlots, normalizeLocale, pickLocale } from "../src/client/index.mjs";
import { startHost } from "../src/host/index.mjs";

test("normalizeLocale and pickLocale follow slotTitle fallback rules", () => {
  assert.equal(normalizeLocale("zh-CN"), "zh-CN");
  assert.equal(normalizeLocale("en"), "en");
  assert.equal(normalizeLocale("en-US"), "en");
  assert.equal(normalizeLocale("ja"), "zh-CN");
  assert.equal(normalizeLocale(null), "zh-CN");

  assert.equal(pickLocale("  hello  ", "zh-CN"), "hello");
  assert.equal(pickLocale({ "zh-CN": "天气", en: "Weather" }, "zh-CN"), "天气");
  assert.equal(pickLocale({ "zh-CN": "天气", en: "Weather" }, "en"), "Weather");
  assert.equal(pickLocale({ "zh-CN": "天气" }, "en"), "天气");
  assert.equal(pickLocale({ en: "Weather" }, "zh-CN"), "Weather");
  assert.equal(pickLocale({ zh: "简中", en: "English" }, "zh-CN"), "简中");
  assert.equal(pickLocale({ fr: "Bonjour" }, "en"), "Bonjour");
  assert.equal(pickLocale({}, "en"), "");
  assert.equal(pickLocale(null, "en"), "");
});

test("host ctx.locale exposes initial locale, pushes changes, and cleans up on plugin stop", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-locale-host-"));
  try {
    writeFileSync(
      join(dir, "reader.mjs"),
      `export const inject = ["locale"];
export const seen = [];
export let currentLocale = null;
export let picked = null;
export function apply(ctx) {
  currentLocale = ctx.locale.current;
  picked = ctx.locale.pick({ "zh-CN": "中文", en: "English" });
  ctx.locale.onChange((next) => {
    seen.push({ next, picked: ctx.locale.pick({ "zh-CN": "中文", en: "English" }) });
  });
}
`,
    );
    writeFileSync(join(dir, "plugins.yml"), "- id: reader\n  name: ./reader.mjs\n");

    const host = await startHost({ dir, locale: "en" });
    await host.settle();
    const mod = await import(`${new URL(`file://${join(dir, "reader.mjs")}`).href}`);
    assert.equal(host.locale.current(), "en");
    assert.equal(mod.currentLocale, "en");
    assert.equal(mod.picked, "English");

    assert.equal(host.locale.set("en-US"), false);
    assert.equal(host.locale.set("zh-CN"), true);
    assert.deepEqual(mod.seen, [{ next: "zh-CN", picked: "中文" }]);

    await host.stop();
    host.locale.set("en");
    assert.equal(mod.seen.length, 1);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("client loader injects ctx.locale and unsubscribes when the plugin unloads", async () => {
  const store = createLocaleStore("en");
  const seen = [];
  let initial = null;
  let picked = null;
  const registry = createSlots({ "island.page/v1": { kind: "list", perPlugin: 2, meta: [] } }, { window: "island" });
  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    locale: store,
    checkFile: async () => {},
    importModule: async () => ({
      default(ctx) {
        initial = ctx.locale.current;
        picked = ctx.locale.pick({ "zh-CN": "标题", en: "Title" });
        ctx.locale.onChange((next) => seen.push(next));
      },
    }),
  });

  await loader.sync([{ id: "one", plugin: "one", window: "island", path: "one/island.js", version: "1" }]);
  assert.equal(initial, "en");
  assert.equal(picked, "Title");

  store.set("zh-CN");
  assert.deepEqual(seen, ["zh-CN"]);

  await loader.sync([]);
  store.set("en");
  assert.deepEqual(seen, ["zh-CN"]);
});

test("bindDocumentLocale keeps LocaleStore synchronized with documentElement.lang and storage events", () => {
  const store = createLocaleStore("zh-CN");
  const observed = [];
  store.onChange((next) => observed.push(next));

  const doc = { documentElement: { lang: "en" } };
  let storageValue = null;
  let observerCallback = null;
  let disconnected = false;
  const storageListeners = new Set();

  class FakeMutationObserver {
    constructor(cb) {
      observerCallback = cb;
    }
    observe() {}
    disconnect() {
      disconnected = true;
    }
  }

  const win = {
    localStorage: { getItem: (key) => (key === "fuyu-locale" ? storageValue : null) },
    addEventListener: (type, fn) => {
      if (type === "storage") storageListeners.add(fn);
    },
    removeEventListener: (type, fn) => {
      if (type === "storage") storageListeners.delete(fn);
    },
  };

  const stop = bindDocumentLocale(store, { document: doc, window: win, MutationObserver: FakeMutationObserver });
  assert.equal(store.current(), "en");
  assert.deepEqual(observed, ["en"]);

  doc.documentElement.lang = "zh-CN";
  observerCallback();
  assert.equal(store.current(), "zh-CN");

  storageValue = "en";
  for (const fn of storageListeners) fn({ key: "fuyu-locale" });
  assert.equal(store.current(), "en");
  assert.deepEqual(observed, ["en", "zh-CN", "en"]);

  stop();
  assert.equal(disconnected, true);
  assert.equal(storageListeners.size, 0);
});

test("createPluginLocaleClient binds ctx.locale, picks localized copy, and cleans up on rebind", () => {
  const storeA = createLocaleStore("en");
  const storeB = createLocaleStore("zh-CN");
  const ctxA = {
    locale: {
      get current() {
        return storeA.current();
      },
      onChange: (listener) => storeA.onChange(listener),
    },
  };
  const ctxB = {
    locale: {
      get current() {
        return storeB.current();
      },
      onChange: (listener) => storeB.onChange(listener),
    },
  };

  const client = createPluginLocaleClient(ctxA);
  const events = [];
  const off = client.onChange((next) => events.push(next));

  assert.equal(client.current(), "en");
  assert.equal(client.pick({ "zh-CN": "天气", en: "Weather" }), "Weather");

  storeA.set("zh-CN");
  assert.deepEqual(events, ["zh-CN"]);

  const unbindB = client.bind(ctxB);
  storeA.set("en");
  assert.equal(client.current(), "zh-CN");
  assert.deepEqual(events, ["zh-CN"]);

  storeB.set("en");
  assert.deepEqual(events, ["zh-CN", "en"]);
  assert.equal(client.pick({ "zh-CN": "天气", en: "Weather" }), "Weather");

  off();
  unbindB();
  storeB.set("zh-CN");
  assert.deepEqual(events, ["zh-CN", "en"]);
});
