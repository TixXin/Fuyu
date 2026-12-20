import assert from "node:assert/strict";
import { test } from "node:test";
import { clipboardSurface, forwardClipboard } from "../../../plugins/v3/official/mobile-bridge/src/clipboardSurface.ts";
import { SurfaceHub } from "../../../plugins/v3/official/mobile-bridge/src/surfaces.ts";
import { createHandlers as createFakeHandlers, createState } from "../../../scripts/mobile/fake-desktop/handlers.mjs";
import {
  applyFavorite,
  applyRemove,
  canFavoriteClipboard,
  canRemoveClipboard,
  clipMutationErrorKey,
  deleteConfirmPreview,
  isFavoriteDeleteBlocked,
} from "../../../src/mobile/src/core/clipboardActions.ts";
import { isChanged } from "../../../src/mobile/src/core/clipboardSurface.ts";
import { createDemoClient } from "../../../src/mobile/src/core/demo/index.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { auditName } from "../../../src/mobile/src/ui/computer/auditName.ts";

function createGrantStub() {
  const grants = new Map();
  const audit = [];
  return {
    grants,
    audit,
    set(pluginId, access) {
      grants.set(pluginId, { pluginId, read: false, write: false, control: false, ...access });
    },
    client: {
      surfaces: async () => ({ plugins: [] }),
      grants: async () => ({ grants: [...grants.values()] }),
      authorize: async ({ plugin, device, level, method }) => {
        const current = grants.get(plugin);
        if (!current?.[level]) {
          audit.unshift({ pluginId: plugin, device, level, method, outcome: "denied" });
          throw Object.assign(new Error("denied"), { code: "permission-denied" });
        }
        return { ok: true };
      },
      record: async ({ plugin, device, level, method, outcome }) => {
        audit.unshift({ pluginId: plugin, device, level, method, outcome });
        return { ok: true };
      },
      audit: async () => ({ entries: audit }),
      revoke: async () => ({ grants: [...grants.values()] }),
      on: () => () => undefined,
    },
  };
}

test("read-only grant refuses setFavorite and remove at protocol layer and audits denials", async () => {
  const favorites = [];
  const removed = [];
  const clipboard = {
    history: async () => ({ items: [{ id: "c1", text: "hello", truncated: false, copiedAt: 10, favorite: false, masked: false, kind: "text" }] }),
    image: async () => {
      throw Object.assign(new Error("gone"), { code: "not-found" });
    },
    copyText: async () => ({ ok: true }),
    pasteText: async () => ({ ok: true }),
    setFavorite: async (params) => {
      favorites.push(params);
      return { ok: true };
    },
    remove: async (params) => {
      removed.push(params);
      return { ok: true };
    },
    on: () => () => undefined,
  };
  const stub = createGrantStub();
  const hub = new SurfaceHub(stub.client);
  hub.addBuiltin(clipboardSurface(clipboard));

  const call = (method, params) =>
    hub.call({ plugin: "builtin:clipboard", surface: "clipboard", method, params }, "phone-1", "lan");

  await assert.rejects(call("setFavorite", { id: "c1", favorite: true }), (err) => err.code === "NOT_GRANTED");
  await assert.rejects(call("remove", { id: "c1" }), (err) => err.code === "NOT_GRANTED");

  stub.set("builtin:clipboard", { read: true, write: false, control: false });
  await hub.refreshGrants();
  await assert.rejects(call("setFavorite", { id: "c1", favorite: true }), (err) => err.code === "NOT_GRANTED");
  await assert.rejects(call("remove", { id: "c1" }), (err) => err.code === "NOT_GRANTED");
  assert.deepEqual(favorites, []);
  assert.deepEqual(removed, []);
  assert.equal(stub.audit[0].method, "remove");
  assert.equal(stub.audit[0].outcome, "denied");
  assert.equal(stub.audit[1].method, "setFavorite");
  assert.equal(stub.audit[1].outcome, "denied");

  stub.set("builtin:clipboard", { read: true, write: true, control: false });
  await hub.refreshGrants();
  assert.deepEqual(await call("setFavorite", { id: "c1", favorite: true }), { ok: true, id: "c1", favorite: true });
  assert.deepEqual(await call("setFavorite", { id: "c1", favorite: false }), { ok: true, id: "c1", favorite: false });
  assert.deepEqual(await call("remove", { id: "c1" }), { ok: true, id: "c1" });
  assert.deepEqual(favorites, [{ id: "c1", favorite: true }, { id: "c1", favorite: false }]);
  assert.deepEqual(removed, [{ id: "c1" }]);
});

test("setFavorite and remove validate untrusted params and map desktop errors", async () => {
  const mode = { fav: "not-found", rem: "masked" };
  const clipboard = {
    history: async () => ({ items: [] }),
    image: async () => {
      throw Object.assign(new Error("gone"), { code: "not-found" });
    },
    copyText: async () => ({ ok: true }),
    pasteText: async () => ({ ok: true }),
    setFavorite: async () => {
      throw Object.assign(new Error("err"), { code: mode.fav });
    },
    remove: async () => {
      throw Object.assign(new Error("err"), { code: mode.rem });
    },
    on: () => () => undefined,
  };
  const stub = createGrantStub();
  stub.set("builtin:clipboard", { read: true, write: true, control: false });
  const hub = new SurfaceHub(stub.client);
  hub.addBuiltin(clipboardSurface(clipboard));
  await hub.refreshGrants();
  const call = (method, params) =>
    hub.call({ plugin: "builtin:clipboard", surface: "clipboard", method, params }, "phone-1", "lan");

  await assert.rejects(call("setFavorite", { id: "", favorite: true }), (err) => err.code === "BAD_PARAMS");
  await assert.rejects(call("setFavorite", { id: "x".repeat(129), favorite: true }), (err) => err.code === "BAD_PARAMS");
  await assert.rejects(call("setFavorite", { id: "c1" }), (err) => err.code === "BAD_PARAMS");
  await assert.rejects(call("setFavorite", { id: "c1", favorite: "yes" }), (err) => err.code === "BAD_PARAMS");
  await assert.rejects(call("remove", { id: "" }), (err) => err.code === "BAD_PARAMS");
  await assert.rejects(call("remove", { id: "x".repeat(129) }), (err) => err.code === "BAD_PARAMS");

  await assert.rejects(call("setFavorite", { id: "c1", favorite: true }), (err) => err.code === "NOT_FOUND");
  await assert.rejects(call("remove", { id: "c1" }), (err) => err.code === "NOT_FOUND");

  mode.fav = "no-method";
  mode.rem = "no-method";
  await assert.rejects(call("setFavorite", { id: "c1", favorite: true }), (err) => err.code === "UNSUPPORTED");
  await assert.rejects(call("remove", { id: "c1" }), (err) => err.code === "UNSUPPORTED");

  mode.fav = "inactive";
  mode.rem = "peer-gone";
  await assert.rejects(call("setFavorite", { id: "c1", favorite: true }), (err) => err.code === "UNAVAILABLE");
  await assert.rejects(call("remove", { id: "c1" }), (err) => err.code === "UNAVAILABLE");

  mode.rem = "favorite";
  await assert.rejects(call("remove", { id: "c1" }), (err) => err.code === "FAVORITE_PROTECTED");
});

test("forwardClipboard forwards changed events when watched", async () => {
  const listeners = new Map();
  const clipboard = {
    history: async () => ({ items: [] }),
    image: async () => {
      throw new Error("no");
    },
    copyText: async () => ({ ok: true }),
    pasteText: async () => ({ ok: true }),
    on: (event, fn) => {
      listeners.set(event, fn);
      return () => listeners.delete(event);
    },
  };
  const emitted = [];
  let watched = false;
  const hub = {
    watched: () => watched,
    publish: (plugin, surface, event, data) => {
      emitted.push({ plugin, surface, event, data });
      return Promise.resolve(1);
    },
  };
  const off = forwardClipboard(clipboard, hub);
  listeners.get("changed")?.({ at: 100 });
  assert.equal(emitted.length, 0);
  watched = true;
  listeners.get("changed")?.({ at: 200 });
  assert.deepEqual(emitted, [{ plugin: "builtin:clipboard", surface: "clipboard", event: "changed", data: { at: 200 } }]);
  off();
});

test("mobile clipboard mutation helpers gate by write grant and bridge methods", () => {
  const fullMethods = ["history", "copyText", "setFavorite", "remove"];
  const oldMethods = ["history", "copyText"];
  assert.equal(canFavoriteClipboard({ read: true, write: true, control: false }, true, fullMethods), true);
  assert.equal(canFavoriteClipboard({ read: true, write: false, control: false }, true, fullMethods), false);
  assert.equal(canFavoriteClipboard({ read: true, write: true, control: false }, false, fullMethods), false);
  assert.equal(canFavoriteClipboard({ read: true, write: true, control: false }, true, oldMethods), false);

  assert.equal(canRemoveClipboard({ read: true, write: true, control: false }, true, fullMethods), true);
  assert.equal(canRemoveClipboard({ read: true, write: false, control: false }, true, fullMethods), false);
  assert.equal(canRemoveClipboard({ read: true, write: true, control: false }, true, oldMethods), false);

  const items = [
    { id: "a", text: "first\nline", truncated: false, copiedAt: 20, favorite: false, kind: "text" },
    { id: "b", text: "", truncated: false, copiedAt: 10, favorite: true, kind: "image", image: { width: 100, height: 100, bytes: 500 } },
  ];
  assert.equal(applyFavorite(items, "a", true)[0].favorite, true);
  assert.equal(applyFavorite(items, "a", true)[1].favorite, true);
  assert.deepEqual(applyRemove(items, "a").map((item) => item.id), ["b"]);
  assert.equal(deleteConfirmPreview(items[0], "Image"), "first line");
  assert.equal(deleteConfirmPreview(items[1], "图片 100×100"), "图片 100×100");
  assert.equal(deleteConfirmPreview({ ...items[0], text: "x".repeat(80) }, "Image").length, 60);

  assert.equal(isChanged({ plugin: "builtin:clipboard", surface: "clipboard", event: "changed", data: { at: 1 } }), true);
  assert.equal(isChanged({ plugin: "builtin:media", surface: "media", event: "changed", data: {} }), false);

  assert.equal(clipMutationErrorKey("NOT_GRANTED"), "clipNotGranted");
  assert.equal(clipMutationErrorKey("NOT_FOUND"), "clipGone");
  assert.equal(clipMutationErrorKey("FAVORITE_PROTECTED"), "clipDeleteFavorite");
  assert.equal(clipMutationErrorKey("favorite"), "clipDeleteFavorite");
  assert.equal(isFavoriteDeleteBlocked(items[0]), false);
  assert.equal(isFavoriteDeleteBlocked(items[1]), true);
  assert.ok(zh.clipDeleteFavoriteTitle.length > 0 && zh.clipDeleteFavorite.includes("取消收藏"));
  assert.ok(en.clipDeleteFavoriteTitle.length > 0 && en.clipDeleteFavorite.toLowerCase().includes("unfavorite"));
  assert.equal(clipMutationErrorKey("UNSUPPORTED"), "clipFeatureUnsupported");
  assert.equal(clipMutationErrorKey("NOT_DECLARED"), "clipFeatureUnsupported");
  assert.equal(clipMutationErrorKey("RATE_LIMITED"), "surfaceBusy");
  assert.equal(clipMutationErrorKey("NO_LINK"), "filesOffline");

  assert.equal(auditName({ at: 1, device: "Phone", plugin: "builtin:clipboard", level: "write", method: "setFavorite", outcome: "succeeded" }, (k) => zh[k]), "剪贴板 · 收藏剪贴板记录");
  assert.equal(auditName({ at: 1, device: "Phone", plugin: "builtin:clipboard", level: "write", method: "remove", outcome: "succeeded" }, (k) => zh[k]), "剪贴板 · 删除剪贴板记录");
  assert.equal(auditName({ at: 1, device: "Phone", plugin: "builtin:timers", level: "write", method: "remove", outcome: "succeeded" }, (k) => zh[k]), "计时器 · 删计时器");
  assert.equal(auditName({ at: 1, device: "Phone", plugin: "builtin:clipboard", level: "write", method: "remove", outcome: "succeeded" }, (k) => en[k]).includes("remove"), false);
});

test("fake-desktop and demo mode persist favorite and delete and refuse under read-only grant", async () => {
  let changedCount = 0;
  const state = createState("normal", "Fake Mac");
  const handlers = createFakeHandlers(state, {
    appended: () => undefined,
    closed: () => undefined,
    todos: () => undefined,
    clipboardChanged: () => {
      changedCount += 1;
    },
  });
  const call = (method, params) => handlers["surfaces.call"]({ plugin: "builtin:clipboard", surface: "clipboard", method, params }, {});

  const before = await call("history", { limit: 10 });
  const firstId = before.items[0].id;
  await call("setFavorite", { id: firstId, favorite: true });
  assert.equal((await call("history", { limit: 10 })).items.find((item) => item.id === firstId).favorite, true);
  await assert.rejects(call("remove", { id: firstId }), (err) => err.code === "FAVORITE_PROTECTED");
  await call("setFavorite", { id: firstId, favorite: false });
  assert.equal((await call("history", { limit: 10 })).items.find((item) => item.id === firstId).favorite, false);
  await call("remove", { id: firstId });
  assert.equal((await call("history", { limit: 10 })).items.some((item) => item.id === firstId), false);
  assert.equal(changedCount, 3);

  state.revoked.add("builtin:clipboard:write");
  await assert.rejects(call("setFavorite", { id: "c2", favorite: true }), (err) => err.code === "NOT_GRANTED");
  await assert.rejects(call("remove", { id: "c2" }), (err) => err.code === "NOT_GRANTED");

  const demo = createDemoClient({ lang: "zh" });
  const demoBefore = await demo.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "history", params: { limit: 10 } });
  const demoId = demoBefore.items[0].id;
  await demo.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "setFavorite", params: { id: demoId, favorite: true } });
  const demoFav = await demo.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "history", params: { limit: 10 } });
  assert.equal(demoFav.items.find((item) => item.id === demoId).favorite, true);
  await assert.rejects(
    demo.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "remove", params: { id: demoId } }),
    (err) => err.code === "FAVORITE_PROTECTED",
  );
  await demo.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "setFavorite", params: { id: demoId, favorite: false } });
  await demo.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "remove", params: { id: demoId } });
  const demoAfter = await demo.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "history", params: { limit: 10 } });
  assert.equal(demoAfter.items.some((item) => item.id === demoId), false);
  demo.close();
});
