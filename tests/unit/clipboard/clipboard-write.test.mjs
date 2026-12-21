import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { deflateSync } from "node:zlib";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { MOBILE_GATEWAY_PLUGIN, clipboardV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { clipboardSurface, forwardClipboard } from "../../../plugins/v3/official/mobile-bridge/src/clipboardSurface.ts";
import { SurfaceHub } from "../../../plugins/v3/official/mobile-bridge/src/surfaces.ts";
import { sendFile } from "../../../src/mobile/src/core/fileTransfer.ts";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const SEND_METHODS = { start: "imagePut", chunk: "imagePutChunk", done: "imagePutDone", cancel: "imagePutCancel" };

function makePng(width, height) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr.set([8, 2, 0, 0, 0], 8);
  const chunk = (type, body) => {
    const out = Buffer.alloc(12 + body.length);
    out.writeUInt32BE(body.length, 0);
    Buffer.from(type).copy(out, 4);
    body.copy(out, 8);
    return out;
  };
  const body = deflateSync(Buffer.alloc(Math.min(width, 4) * 3 + 1));
  return Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"), chunk("IHDR", ihdr), chunk("IDAT", body), chunk("IEND", Buffer.alloc(0))]);
}

function fakeRust(methods) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const seen = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    seen.push(message);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    try {
      write({ id: message.id, result: await method(message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code, message: error.message, ...(error.data ? { data: error.data } : {}) } });
    }
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  return {
    rpc,
    asked: (method) => seen.filter((message) => message.method === method).map((message) => message.params),
    send: (name, data) => write({ method: "event", params: { name, data } }),
  };
}

async function openHost(t, methods) {
  const dir = mkdtempSync(join(tmpdir(), "clipboard-write-"));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const rust = fakeRust(methods);
  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc });
  t.after(async () => {
    await host.stop();
    rmSync(dir, { recursive: true, force: true });
  });
  await host.settle();
  const mount = async (id, opts = null) => {
    let client;
    const fork = host.ctx.plugin({
      name: id,
      apply: (ctx) => void (client = ctx.services.get(clipboardV1)),
    });
    await host.settle();
    if (opts !== null) {
      const entries = [...host.ctx.loader.entries(), { fork, options: { id, name: id, ...opts } }];
      host.ctx.loader.entries = () => entries;
    }
    return client;
  };
  return { host, rust, mount };
}

function createGrantStub() {
  const grants = new Map();
  return {
    set(pluginId, access) {
      grants.set(pluginId, { pluginId, read: false, write: false, control: false, ...access });
    },
    client: {
      surfaces: async () => ({ plugins: [] }),
      grants: async () => ({ grants: [...grants.values()] }),
      authorize: async ({ plugin, level }) => {
        if (!grants.get(plugin)?.[level]) throw Object.assign(new Error("denied"), { code: "permission-denied" });
        return { ok: true };
      },
      record: async () => ({ ok: true }),
      audit: async () => ({ entries: [] }),
      revoke: async () => ({ grants: [...grants.values()] }),
      on: () => () => undefined,
    },
  };
}

const SAMPLE_PNG = makePng(32, 24);
const SAMPLE_B64 = SAMPLE_PNG.toString("base64");

test("clipboard/v1 write methods allow only authorized host callers and reject windows, restricted and ungranted plugins", async (t) => {
  const grants = { "@demo/granted": true, "@demo/ungranted": false };
  const { host, rust, mount } = await openHost(t, {
    "systemControl.grantStatus": ({ pluginId }) => ({ computer: grants[pluginId] === true }),
    "clipboard.copyImage": () => ({ ok: true, id: "img-1", width: 32, height: 24 }),
    "clipboard.setFavorite": ({ id, favorite }) => ({ ok: true, id, favorite }),
    "clipboard.remove": ({ id }) => ({ ok: true, id }),
  });

  const unknown = await mount("@demo/unregistered", null);
  const undeclared = await mount("@demo/plain", { [SOURCE]: { source: "market", declared: { permissions: [] } } });
  const ungranted = await mount("@demo/ungranted", { [SOURCE]: { source: "market", declared: { permissions: ["computer:control"] } } });
  const restricted = await mount("@demo/restricted", { [TIER]: "restricted", [SOURCE]: { source: "manual", declared: { permissions: ["computer:control"] } } });
  const manualBridge = await mount(MOBILE_GATEWAY_PLUGIN, { [SOURCE]: { source: "manual", declared: { permissions: ["computer:control"] } } });
  const granted = await mount("@demo/granted", { [SOURCE]: { source: "market", declared: { permissions: ["computer:control"] } } });
  const builtin = await mount("actions-helper", { [SOURCE]: { source: "builtin" } });

  const calls = [
    ["copyImage", { data: SAMPLE_B64, mime: "image/png", width: 32, height: 24 }],
    ["setFavorite", { id: "c-1", favorite: true }],
    ["remove", { id: "c-1" }],
  ];

  for (const [method, params] of calls) {
    await assert.rejects(() => unknown[method](params), { code: "forbidden" });
    await assert.rejects(() => undeclared[method](params), (err) => err.code === "permission-undeclared" && err.data?.permission === "computer:control");
    await assert.rejects(() => ungranted[method](params), { code: "forbidden" });
    await assert.rejects(() => restricted[method](params), { code: "forbidden" });
    await assert.rejects(() => manualBridge[method](params), { code: "forbidden" });
    await assert.rejects(() => host.serviceHub.windowCall("service.call", { service: "clipboard/v1", method, params }, "island", null), { code: "forbidden" });
    await assert.rejects(() => host.serviceHub.windowCall("service.call", { service: "clipboard/v1", method, params }, "plugin-window-1", "@demo/granted"), { code: "forbidden" });
    await assert.rejects(() => host.serviceHub.windowCall("service.call", { service: "clipboard/v1", method, params }, "peer", "@demo/restricted"), { code: "forbidden" });
  }

  assert.equal(rust.asked("clipboard.copyImage").length, 0);
  assert.equal(rust.asked("clipboard.setFavorite").length, 0);
  assert.equal(rust.asked("clipboard.remove").length, 0);

  assert.deepEqual(await granted.copyImage({ data: SAMPLE_B64, mime: "image/png", width: 32, height: 24 }), { ok: true, id: "img-1", width: 32, height: 24 });
  assert.deepEqual(await granted.setFavorite({ id: "c-1", favorite: true }), { ok: true, id: "c-1", favorite: true });
  assert.deepEqual(await granted.remove({ id: "c-1" }), { ok: true, id: "c-1" });
  assert.deepEqual(await builtin.setFavorite({ id: "c-2", favorite: false }), { ok: true, id: "c-2", favorite: false });

  assert.equal(rust.asked("clipboard.copyImage").length, 1);
  assert.equal(rust.asked("clipboard.setFavorite").length, 2);
  assert.equal(rust.asked("clipboard.remove").length, 1);
});

test("clipboard/v1 validates write parameters and propagates Rust error codes", async (t) => {
  const { rust, mount } = await openHost(t, {
    "clipboard.copyImage": ({ mime }) => {
      if (mime === "image/jpeg") throw Object.assign(new Error("too big"), { code: "too-large" });
      throw Object.assign(new Error("off"), { code: "inactive" });
    },
    "clipboard.setFavorite": ({ id }) => {
      if (id === "secret") throw Object.assign(new Error("sensitive"), { code: "masked" });
      throw Object.assign(new Error("gone"), { code: "not-found" });
    },
    "clipboard.remove": ({ id }) => {
      if (id === "secret") throw Object.assign(new Error("sensitive"), { code: "masked" });
      if (id === "fav") throw Object.assign(new Error("favorite"), { code: "favorite" });
      throw Object.assign(new Error("gone"), { code: "not-found" });
    },
  });
  const bridge = await mount(MOBILE_GATEWAY_PLUGIN, { [SOURCE]: { source: "market", official: true } });

  await assert.rejects(() => bridge.copyImage({ data: "", mime: "image/png" }), { code: "bad-params" });
  await assert.rejects(() => bridge.copyImage({ data: SAMPLE_B64, mime: "image/webp" }), { code: "bad-params" });
  await assert.rejects(() => bridge.copyImage({ data: SAMPLE_B64, mime: "image/png", extra: 1 }), { code: "bad-params" });
  await assert.rejects(() => bridge.copyImage({ data: "A".repeat(28_000_000), mime: "image/png" }), { code: "too-large" });
  await assert.rejects(() => bridge.setFavorite({ id: "", favorite: true }), { code: "bad-params" });
  await assert.rejects(() => bridge.setFavorite({ id: "c-1", favorite: "yes" }), { code: "bad-params" });
  await assert.rejects(() => bridge.remove({ id: "" }), { code: "bad-params" });
  await assert.rejects(() => bridge.remove({ id: "c-1", extra: true }), { code: "bad-params" });
  assert.equal(rust.asked("clipboard.copyImage").length, 0);

  await assert.rejects(() => bridge.copyImage({ data: SAMPLE_B64, mime: "image/jpeg" }), { code: "too-large" });
  await assert.rejects(() => bridge.copyImage({ data: SAMPLE_B64, mime: "image/png" }), (err) => err.code === "peer-gone" && err.data?.reason === "inactive");
  await assert.rejects(() => bridge.setFavorite({ id: "secret", favorite: true }), { code: "masked" });
  await assert.rejects(() => bridge.setFavorite({ id: "missing", favorite: true }), { code: "not-found" });
  await assert.rejects(() => bridge.remove({ id: "secret" }), { code: "masked" });
  await assert.rejects(() => bridge.remove({ id: "fav" }), { code: "favorite" });
  await assert.rejects(() => bridge.remove({ id: "missing" }), { code: "not-found" });
});

test("mobile-bridge clipboardSurface works end-to-end against the real clipboard host", async (t) => {
  const items = new Map([
    ["c-1", { id: "c-1", text: "hello", truncated: false, copiedAt: 10, favorite: false, masked: false, kind: "text" }],
    ["c-secret", { id: "c-secret", text: "****", truncated: false, copiedAt: 9, favorite: false, masked: true, kind: "text" }],
  ]);
  const { rust, mount } = await openHost(t, {
    "clipboard.history": () => ({ items: [...items.values()] }),
    "clipboard.watch": ({ enabled }) => ({ watching: enabled }),
    "clipboard.copyImage": ({ data, mime }) => {
      const bytes = Buffer.from(data, "base64");
      assert.equal(mime, "image/png");
      const width = bytes.readUInt32BE(16);
      const height = bytes.readUInt32BE(20);
      const scale = Math.min(1, 4096 / Math.max(width, height));
      const outW = Math.max(1, Math.round(width * scale));
      const outH = Math.max(1, Math.round(height * scale));
      const id = `img-${items.size + 1}`;
      items.set(id, { id, text: "", truncated: false, copiedAt: 20, favorite: false, masked: false, kind: "image", image: { width: outW, height: outH, bytes: bytes.length } });
      return { ok: true, id, width: outW, height: outH };
    },
    "clipboard.setFavorite": ({ id, favorite }) => {
      const item = items.get(id);
      if (!item) throw Object.assign(new Error("gone"), { code: "not-found" });
      if (item.masked) throw Object.assign(new Error("masked"), { code: "masked" });
      item.favorite = favorite;
      return { ok: true, id, favorite };
    },
    "clipboard.remove": ({ id }) => {
      const item = items.get(id);
      if (!item) throw Object.assign(new Error("gone"), { code: "not-found" });
      if (item.masked) throw Object.assign(new Error("masked"), { code: "masked" });
      if (item.favorite) throw Object.assign(new Error("favorite"), { code: "favorite" });
      items.delete(id);
      return { ok: true, id };
    },
  });

  const bridgeClient = await mount(MOBILE_GATEWAY_PLUGIN, { [SOURCE]: { source: "market", official: true } });
  const stub = createGrantStub();
  stub.set("builtin:clipboard", { read: true, write: true, control: false });
  const hub = new SurfaceHub(stub.client);
  hub.addBuiltin(clipboardSurface(bridgeClient));
  await hub.refreshGrants();

  const published = [];
  const offForward = forwardClipboard(bridgeClient, {
    watched: () => true,
    publish: (plugin, surface, event, data) => {
      published.push({ plugin, surface, event, data });
      return Promise.resolve(1);
    },
  });
  t.after(() => offForward());

  let doneResult = null;
  const call = async (method, params) => {
    const res = await hub.call({ plugin: "builtin:clipboard", surface: "clipboard", method, params }, "phone-1", "lan");
    if (method === "imagePutDone") doneResult = res;
    return res;
  };

  const widePng = makePng(6000, 3000);
  await sendFile(call, { name: "wide.png", bytes: widePng.length, read: async (off, len) => widePng.subarray(off, off + len) }, {
    methods: SEND_METHODS,
    startParams: { mime: "image/png", bytes: widePng.length, width: 6000, height: 3000 },
  });
  assert.equal(doneResult.ok, true);
  assert.equal(doneResult.width, 4096);
  assert.equal(doneResult.height, 2048);
  assert.ok(doneResult.id);

  assert.deepEqual(await call("setFavorite", { id: "c-1", favorite: true }), { ok: true, id: "c-1", favorite: true });
  assert.equal(items.get("c-1").favorite, true);
  await assert.rejects(() => call("setFavorite", { id: "c-secret", favorite: true }), (err) => err.code === "NOT_FOUND");
  await assert.rejects(() => call("remove", { id: "c-secret" }), (err) => err.code === "NOT_FOUND");
  await assert.rejects(() => call("remove", { id: "c-1" }), (err) => err.code === "FAVORITE_PROTECTED");
  assert.equal(items.has("c-1"), true);
  assert.deepEqual(await call("setFavorite", { id: "c-1", favorite: false }), { ok: true, id: "c-1", favorite: false });
  assert.deepEqual(await call("remove", { id: "c-1" }), { ok: true, id: "c-1" });
  assert.equal(items.has("c-1"), false);

  rust.send("clipboard.changed", { at: 999, count: items.size, latestId: doneResult.id });
  await new Promise((resolve) => setTimeout(resolve, 40));
  assert.ok(published.some((event) => event.event === "changed" && event.data.at === 999));
});
