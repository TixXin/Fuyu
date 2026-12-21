import assert from "node:assert/strict";
import { test } from "node:test";
import { createBridge, createLoader, createSlots } from "@fuyu/plugin-base/client";

const View = () => null;

function fakeModules(table) {
  const imported = [];
  return {
    imported,
    importModule: async (url) => {
      imported.push(url);
      const path = new URL(url).pathname.slice(1);
      const module = table[path];
      if (!module) throw new Error(`no module at ${path}`);
      return module;
    },
    checkFile: async (url) => {
      if (!table[new URL(url).pathname.slice(1)]) throw new Error(`the file is missing: ${url}`);
    },
  };
}

const entry = (id, path, version = "1") => ({ id, plugin: id.split("#")[0], window: "main", path, version });

test("a plugin's window code is loaded, puts its items in slots, and they go when the plugin goes", async () => {
  const registry = createSlots({ "island.page/v1": {} });
  const modules = fakeModules({
    "hello/island.js": { default: (ctx) => ctx.slots.add("island.page/v1", { id: "hello", component: View }) },
  });
  const loader = createLoader({ registry, base: "fuyu-plugin://localhost", ...modules });
  await loader.sync([entry("hello#1", "hello/island.js")]);
  assert.deepEqual(registry.items("island.page/v1").map((item) => [item.id, item.owner]), [["hello", "hello"]]);
  assert.equal(loader.status().get("hello#1").state, "running");
  assert.equal(modules.imported[0], "fuyu-plugin://localhost/hello/island.js?v=1");
  await loader.sync([]);
  assert.deepEqual(registry.items("island.page/v1"), []);
  assert.equal(loader.status().size, 0);
});

test("a new version is loaded from a new address, and the old one's items are gone first", async () => {
  const registry = createSlots({ "island.page/v1": {} });
  const V1 = () => "v1";
  const V2 = () => "v2";
  const table = { "hello/island.js": { default: (ctx) => ctx.slots.add("island.page/v1", { id: "hello", component: V1 }) } };
  const modules = fakeModules(table);
  const loader = createLoader({ registry, base: "fuyu-plugin://localhost", ...modules });
  await loader.sync([entry("hello#1", "hello/island.js", "1")]);
  table["hello/island.js"] = { default: { apply: (ctx) => ctx.slots.add("island.page/v1", { id: "hello", component: V2 }) } };
  await loader.sync([entry("hello#1", "hello/island.js", "2")]);
  assert.deepEqual(modules.imported, ["fuyu-plugin://localhost/hello/island.js?v=1", "fuyu-plugin://localhost/hello/island.js?v=2"]);
  assert.deepEqual(registry.items("island.page/v1").map((item) => item.component), [V2]);
});

test("a missing file, a module without a plugin and a plugin that throws are each reported, and the others still load", async () => {
  const registry = createSlots({ "island.page/v1": {} });
  const modules = fakeModules({
    "empty/island.js": { something: 1 },
    "broken/island.js": {
      default: (ctx) => {
        ctx.slots.add("island.page/v1", { id: "half", component: View });
        throw new Error("broken on purpose");
      },
    },
    "good/island.js": { default: (ctx) => ctx.slots.add("island.page/v1", { id: "good", component: View }) },
  });
  const loader = createLoader({ registry, base: "fuyu-plugin://localhost", ...modules });
  await loader.sync([entry("ghost#1", "ghost/island.js"), entry("empty#1", "empty/island.js"), entry("broken#1", "broken/island.js"), entry("good#1", "good/island.js")]);
  const status = loader.status();
  assert.match(status.get("ghost#1").error, /missing/);
  assert.match(status.get("empty#1").error, /does not export a plugin/);
  assert.equal(status.get("good#1").state, "running");
  assert.deepEqual(registry.items("island.page/v1").map((item) => item.id), ["good"], "the broken plugin's half-made item was taken back");
});

test("a plugin that adds to an invalid slot name fails without taking the window down, while an undefined valid slot waits", async () => {
  const registry = createSlots({ "island.page/v1": {} });
  const modules = fakeModules({
    "lost/island.js": { default: (ctx) => ctx.slots.add("nowhere", { id: "x", component: View }) },
    "early/island.js": { default: (ctx) => ctx.slots.add("nowhere/v1", { id: "y", component: View }) },
  });
  const loader = createLoader({ registry, base: "fuyu-plugin://localhost", ...modules });
  await loader.sync([entry("lost#1", "lost/island.js"), entry("early#1", "early/island.js")]);
  const status = loader.status().get("lost#1");
  assert.equal(status.state, "failed");
  assert.match(status.error, /nowhere/);
  assert.equal(loader.status().get("early#1").state, "running");
  assert.deepEqual(registry.items("nowhere/v1"), []);
  registry.define("nowhere/v1", {});
  assert.deepEqual(registry.items("nowhere/v1").map((item) => item.id), ["y"]);
});

test("a plugin with its own host connection starts only once that connection is ready, so its first ctx.host.call is answered", async () => {
  const registry = createSlots({ "island.page/v1": {} });
  let open = false;
  const bridge = createBridge(async (method, params) => {
    if (!open) throw new Error("the plugin host is not connected");
    return `answer to ${params.method}`;
  });
  const ready = new Promise((resolve) => setTimeout(() => resolve((open = true)), 30));
  const first = [];
  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    connectPlugin: () => ({ bridge, ready }),
    checkFile: async () => {},
    importModule: async () => ({
      default: (ctx) => {
        ctx.host.call("snapshot").then((value) => first.push(value), (error) => first.push(`failed: ${error.message}`));
        ctx.slots.add("island.page/v1", { id: "clock", component: View });
      },
    }),
  });
  await loader.sync([entry("clock#1", "clock/island.js")]);
  await ready;
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.deepEqual(first, ["answer to snapshot"]);
  assert.equal(loader.status().get("clock#1").state, "running");
});

test("a plugin whose own connection never becomes ready still starts when the wait gives up", async () => {
  const registry = createSlots({ "island.page/v1": {} });
  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    connectPlugin: () => ({ bridge: createBridge(async () => { throw new Error("the plugin host is not connected"); }), ready: Promise.resolve(false) }),
    checkFile: async () => {},
    importModule: async () => ({ default: (ctx) => ctx.slots.add("island.page/v1", { id: "offline", component: View }) }),
  });
  await loader.sync([entry("offline#1", "offline/island.js")]);
  assert.equal(loader.status().get("offline#1").state, "running");
  assert.deepEqual(registry.items("island.page/v1").map((item) => item.id), ["offline"]);
});

test("slot items carry the permissions the host gave the window code, and a plugin cannot claim more", async () => {
  const registry = createSlots({ "island.page/v1": {} });
  const modules = fakeModules({
    "pin/island.js": { default: (ctx) => ctx.slots.add("island.page/v1", { id: "pin", component: View, permissions: ["system:read"] }) },
    "plain/island.js": { default: (ctx) => ctx.slots.add("island.page/v1", { id: "plain", component: View, permissions: ["desktop:bounds"] }) },
  });
  const loader = createLoader({ registry, base: "fuyu-plugin://localhost", ...modules });
  await loader.sync([{ ...entry("pin#1", "pin/island.js"), permissions: ["desktop:bounds"] }, entry("plain#1", "plain/island.js")]);
  const items = Object.fromEntries(registry.items("island.page/v1").map((item) => [item.id, item.permissions]));
  assert.deepEqual(items, { pin: ["desktop:bounds"], plain: [] });
  await loader.stop();
});

test("CSS-only updates hot-swap the plugin style element in place without unloading or re-importing the module", async () => {
  const registry = createSlots({ "island.page/v1": {} });
  let mounts = 0;
  let unmounts = 0;
  const table = {
    "dev/@ann/styled/dist/island.js": {
      default: (ctx) => {
        mounts += 1;
        ctx.effect(() => () => {
          unmounts += 1;
        });
        ctx.slots.add("island.page/v1", { id: "styled", component: View });
      },
    },
  };
  const styles = new Map([
    ["fuyu-plugin://localhost/dev/@ann/styled/dist/island.css?v=css-1", ".a { color: blue; }"],
    ["fuyu-plugin://localhost/dev/@ann/styled/dist/island.css?v=css-2", ".a { color: green; }"],
  ]);
  const headChildren = [];
  const documentObject = {
    head: {
      append(node) {
        headChildren.push(node);
      },
    },
    createElement(tag) {
      const node = {
        tag,
        dataset: {},
        textContent: "",
        remove() {
          const at = headChildren.indexOf(node);
          if (at >= 0) headChildren.splice(at, 1);
        },
      };
      return node;
    },
  };
  const modules = fakeModules(table);
  const loader = createLoader({
    registry,
    base: "fuyu-plugin://localhost",
    ...modules,
    documentObject,
    loadStyle: async (url) => {
      if (!styles.has(url)) throw new Error(`missing style ${url}`);
      return styles.get(url);
    },
  });
  const baseEntry = {
    id: "@ann/styled#island",
    plugin: "@ann/styled",
    window: "island",
    path: "dev/@ann/styled/dist/island.js",
    version: "js-1",
    stylePath: "dev/@ann/styled/dist/island.css",
    styleVersion: "css-1",
  };

  await loader.sync([baseEntry]);
  assert.equal(mounts, 1);
  assert.equal(unmounts, 0);
  assert.equal(headChildren.length, 1);
  const styleNode = headChildren[0];
  assert.equal(styleNode.dataset.fuyuPlugin, "@ann/styled");
  assert.equal(styleNode.textContent, ".a { color: blue; }");

  await loader.sync([{ ...baseEntry, styleVersion: "css-2" }]);
  assert.equal(mounts, 1, "CSS-only update does not re-apply the plugin");
  assert.equal(unmounts, 0, "CSS-only update does not dispose the fiber or unmount the React tree");
  assert.equal(modules.imported.length, 1, "CSS-only update does not re-import the JS module");
  assert.equal(headChildren.length, 1);
  assert.equal(headChildren[0], styleNode, "the existing <style> element is updated in place");
  assert.equal(styleNode.textContent, ".a { color: green; }");

  await loader.sync([{ ...baseEntry, stylePath: undefined, styleVersion: undefined }]);
  assert.equal(mounts, 1);
  assert.equal(unmounts, 0);
  assert.equal(headChildren.length, 0, "removing stylePath drops the <style> element without unmounting");

  await loader.sync([baseEntry]);
  assert.equal(headChildren.length, 1);
  await loader.stop();
  assert.equal(headChildren.length, 0, "unloading cleans up the <style> element");
  assert.equal(unmounts, 1);
});
