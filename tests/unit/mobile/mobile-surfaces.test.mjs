import assert from "node:assert/strict";
import { appendFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { createIdentity, decodePairing, MobileClient } from "../../../packages/mobile-client/src/index.mjs";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { clipboardV1, messagesV1 } from "../../../packages/plugin-services/src/index.mjs";
import { DIRECT_ORIGINAL_BYTES, DIRECT_THUMB_BYTES, RELAY_ORIGINAL_BYTES, RELAY_THUMB_BYTES, clipboardSurface, imageLimit } from "../../../plugins/v3/official/mobile-bridge/src/clipboardSurface.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/mobile-bridge", import.meta.url));
const GRANTS_HOST = new URL("../../../src/desktop/ui/features/device-events/host/mobileGrantsHost.mjs", import.meta.url).href;
const ID = "@fuyu/mobile-bridge";
const QUOTES = "@ann/quotes";
const scratch = mkdtempSync(join(tmpdir(), "fuyu-mobile-surfaces-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function fakeRust() {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const vault = new Map();
  const grants = new Map();
  const audit = [];
  const asked = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  const list = () => [...grants.values()];
  const denied = (message) => Object.assign(new Error(message), { code: "permission-denied" });
  const methods = {
    "pluginKernel.secretList": ({ plugin }) => ({ names: [...vault.keys()].filter((key) => key.startsWith(`${plugin}\n`)) }),
    "pluginKernel.secretGet": ({ plugin, name }) => ({ value: vault.get(`${plugin}\n${name}`) ?? null }),
    "pluginKernel.secretSet": ({ plugin, name, value }) => {
      vault.set(`${plugin}\n${name}`, value);
      return { names: [] };
    },
    "pluginKernel.secretRemove": ({ plugin, name }) => {
      vault.delete(`${plugin}\n${name}`);
      return { names: [] };
    },
    "mobileSurface.grants": () => ({ grants: list() }),
    "mobileSurface.audit": () => ({ entries: audit }),
    "mobileSurface.authorize": (site) => {
      asked.push(site);
      if (grants.get(site.pluginId)?.[site.level] !== true) {
        const { bucket: _bucket, ...entry } = site;
        if (site.level !== "read") audit.unshift({ ...entry, outcome: "denied" });
        throw denied(`${site.pluginId} has no ${site.level} grant`);
      }
      return { allowed: true };
    },
    "mobileSurface.record": (site) => {
      audit.unshift(site);
      return { allowed: true };
    },
  };
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    try {
      write({ id: message.id, result: await methods[message.method](message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code ?? "failed", message: error.message } });
    }
  });
  const grant = (pluginId, levels) => {
    grants.set(pluginId, { pluginId, read: false, write: false, control: false, builtin: pluginId.startsWith("builtin:"), updatedAt: 1, ...levels });
    write({ method: "event", params: { name: "mobileSurface.changed", data: { grants: list() } } });
  };
  return { rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }), grant, audit, asked };
}

function freePort() {
  return new Promise((resolve) => {
    const server = createServer();
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

async function until(check, timeoutMs = 5000) {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    const value = await check();
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  return null;
}

const QUOTES_HOST = `import { defineService } from "@fuyu/plugin-base/services";
const fuyuMobileV1 = defineService("fuyu.mobile/v1", { methods: { register: true, unregister: true, respond: true, publish: true }, events: { call: true } });
export function apply(ctx) {
  const mobile = ctx.services.get(fuyuMobileV1);
  const calls = [];
  globalThis.quotesPlugin = { mobile, calls };
  mobile.on("call", (call) => {
    calls.push(call);
    if (call.method === "list") void mobile.respond({ id: call.id, result: { quotes: [{ symbol: "ACME", price: 12 }] } });
    if (call.method === "setAlert") void mobile.respond({ id: call.id, error: { code: "TOO_HIGH", message: "alert price is too high" } });
  });
}
`;

function writeQuotes(dir) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "host.mjs"), QUOTES_HOST);
  writeFileSync(join(dir, "package.json"), JSON.stringify({
    name: QUOTES,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/quotes",
    engines: { fuyu: ">=0.5.0" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "行情", en: "Quotes" },
      description: { "zh-CN": "行情", en: "Quotes" },
      icon: "icon.png",
      categories: ["utilities"],
      host: "host.mjs",
      mobile: { surfaces: [{ id: "quotes", level: "read", methods: ["list"], events: ["changed"] }, { id: "alerts", level: "write", methods: ["setAlert"] }] },
    },
  }));
}

function writeGrantsBuiltin(dir) {
  mkdirSync(join(dir, "mobile-grants"), { recursive: true });
  writeFileSync(join(dir, "mobile-grants", "host.mjs"), `import { provideMobileGrantsService } from ${JSON.stringify(GRANTS_HOST)};\nexport const name = "mobile-grants";\nexport function apply(ctx) {\n  provideMobileGrantsService(ctx);\n}\n`);
  writeFileSync(join(dir, "builtins.json"), JSON.stringify({ format: 1, plugins: [{ id: "mobile-grants", kind: "builtin", root: "mobile-grants", host: "host.mjs", provides: ["mobile-grants/v1"] }] }));
}

test("a paired phone lists surfaces, reads the clipboard only once granted, and reaches a third-party plugin through its manifest", async () => {
  const packed = await pack(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "built"), packDir: join(scratch, "packed") });
  assert.ok(packed.manifest.fuyu.provides.includes("fuyu.mobile/v1"));
  const hostDir = join(scratch, "host");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  writeQuotes(join(hostDir, "quotes"));
  appendFileSync(join(hostDir, "plugins.yml"), `- id: "${QUOTES}"\n  source: dev\n  path: ./quotes\n`);
  const builtinsDir = join(scratch, "builtins");
  writeGrantsBuiltin(builtinsDir);

  const port = await freePort();
  const rust = fakeRust();
  const notices = [];
  const pasted = [];
  const host = await startHost({ dir: hostDir, builtins: builtinsDir, appVersion: "0.5.0", locale: "en", rpc: rust.rpc });
  try {
    const history = [
      { id: "c3", text: "hunter2", truncated: false, copiedAt: 3, favorite: false, masked: true },
      { id: "c2", text: "meeting at 3", truncated: false, copiedAt: 2, favorite: true, masked: false },
    ];
    const clipboard = host.ctx.services.provide(clipboardV1, {
      history: async () => ({ items: history }),
      image: async () => {
        throw Object.assign(new Error("gone"), { code: "not-found" });
      },
      copyText: async () => ({ ok: true }),
      pasteText: async (params) => {
        pasted.push(params);
        return { ok: true };
      },
    });
    host.ctx.services.provide(messagesV1, {
      sources: async () => ({ sources: [] }),
      notify: async (notice) => {
        notices.push(notice);
        return { id: `n${notices.length}` };
      },
      clear: async () => ({ cleared: 0 }),
    });
    await host.settle();
    assert.ok(await until(() => ["running"].includes(host.status().find((entry) => entry.id === ID)?.state)));
    assert.ok(await until(() => globalThis.quotesPlugin));
    const call = (method, params) => host.ctx.clients.call(ID, method, params);

    const on = await call("setConfig", { enabled: true, port, discoverable: false });
    assert.equal(on.running, true, JSON.stringify(on.error));
    const code = decodePairing((await call("startPairing")).pairing.code);
    const phone = new MobileClient({ identity: await createIdentity(), deviceId: "phone-surfaces", deviceName: "Ann's phone", desktop: code.desktop });
    await phone.connect([{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }], { pairingToken: code.token });

    const about = await phone.request("desktop.about");
    for (const method of ["surfaces.list", "surfaces.call", "surfaces.subscribe", "surfaces.unsubscribe"]) assert.ok(about.methods.includes(method), method);

    const before = await phone.request("surfaces.list");
    assert.deepEqual(before.surfaces.map((item) => [item.plugin, item.surface]), [["builtin:clipboard", "clipboard"]], "an unregistered plugin is not listed yet");
    assert.deepEqual(before.surfaces[0].allowed, { read: false, write: false, control: false });
    assert.deepEqual(before.surfaces[0].methods, [{ name: "history", level: "read" }, { name: "image", level: "read" }, { name: "copyText", level: "write" }, { name: "pasteText", level: "control" }]);
    await assert.rejects(phone.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "history" }), (error) => error.code === "NOT_GRANTED");
    await assert.rejects(phone.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "clear" }), (error) => error.code === "NOT_DECLARED");
    await assert.rejects(phone.request("surfaces.call", { plugin: "builtin:nope", surface: "nope", method: "list" }), (error) => error.code === "UNKNOWN_SURFACE");

    rust.grant("builtin:clipboard", { read: true, write: true });
    assert.ok(await until(async () => (await phone.request("surfaces.list")).surfaces[0].allowed.read));
    const read = await phone.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "history", params: { limit: 10 } });
    assert.deepEqual(read, { items: [{ id: "c2", text: "meeting at 3", truncated: false, copiedAt: 2, favorite: true, kind: "text" }], hidden: 1 });
    assert.ok(!JSON.stringify(read).includes("hunter2"), "a masked entry never reaches the phone");
    assert.equal(rust.asked.at(-1).device, "Ann's phone", "the grant table sees the phone's name");
    await assert.rejects(phone.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "pasteText", params: { text: "hi" } }), (error) => error.code === "NOT_GRANTED");
    assert.deepEqual(pasted, []);
    assert.deepEqual(rust.audit[0], { pluginId: "builtin:clipboard", device: "Ann's phone", level: "control", method: "pasteText", outcome: "denied" });

    rust.grant("builtin:clipboard", { read: true, write: true, control: true });
    assert.deepEqual(await phone.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method: "pasteText", params: { text: "hi", enter: true } }), { ok: true });
    assert.deepEqual(pasted, [{ text: "hi", enter: true }]);
    assert.ok(await until(() => rust.audit[0]?.outcome === "succeeded"));
    assert.equal(rust.audit[0].method, "pasteText");
    assert.equal(notices.length, 1);
    assert.match(notices[0].body, /Ann's phone ran pasteText through Clipboard/);

    assert.deepEqual(await phone.request("surfaces.subscribe", { plugin: "builtin:clipboard", surface: "clipboard" }), { watching: true });
    const captured = new Promise((resolve) => phone.on("surfaces.changed", (data) => data.event === "captured" && resolve(data)));
    clipboard.emit("captured", { id: "c9", kind: "text", copiedAt: 9, bytes: 7, files: 0, masked: true });
    clipboard.emit("captured", { id: "c10", kind: "text", copiedAt: 10, bytes: 5, files: 0, masked: false });
    assert.deepEqual(await captured, { plugin: "builtin:clipboard", surface: "clipboard", event: "captured", data: { id: "c10", kind: "text", copiedAt: 10, bytes: 5 } });

    const { mobile, calls } = globalThis.quotesPlugin;
    await assert.rejects(mobile.register({ surface: "secret" }), (error) => error.code === "not-declared");
    await assert.rejects(mobile.register({ surface: "quotes", card: { kind: "controls", controls: [{ kind: "button", id: "b", label: "Go", method: "sell" }] } }), (error) => error.code === "bad-params", "a card cannot point at an undeclared method");
    assert.deepEqual(await mobile.register({ surface: "quotes", card: { kind: "status", value: "ACME 12", tone: "success", extra: "dropped" } }), { registered: true });
    assert.deepEqual(await mobile.register({ surface: "alerts" }), { registered: true });
    const listed = (await phone.request("surfaces.list")).surfaces.find((item) => item.plugin === QUOTES && item.surface === "quotes");
    assert.deepEqual(listed.card, { kind: "status", value: "ACME 12", tone: "success" });
    assert.deepEqual(listed.title, { "zh-CN": "行情", en: "Quotes" });

    await assert.rejects(phone.request("surfaces.call", { plugin: QUOTES, surface: "quotes", method: "list" }), (error) => error.code === "NOT_GRANTED");
    rust.grant(QUOTES, { read: true });
    assert.deepEqual(await phone.request("surfaces.call", { plugin: QUOTES, surface: "quotes", method: "list", params: { market: "us" } }), { quotes: [{ symbol: "ACME", price: 12 }] });
    assert.deepEqual(calls.at(-1), { id: calls.at(-1).id, surface: "quotes", method: "list", level: "read", params: { market: "us" }, device: "Ann's phone" });
    await assert.rejects(phone.request("surfaces.call", { plugin: QUOTES, surface: "quotes", method: "delete" }), (error) => error.code === "NOT_DECLARED", "methods outside the manifest are refused");
    await assert.rejects(phone.request("surfaces.call", { plugin: QUOTES, surface: "alerts", method: "setAlert" }), (error) => error.code === "NOT_GRANTED", "a read grant does not open a write surface");
    rust.grant(QUOTES, { read: true, write: true });
    await assert.rejects(phone.request("surfaces.call", { plugin: QUOTES, surface: "alerts", method: "setAlert", params: { price: 1e9 } }), (error) => error.code === "TOO_HIGH");
    assert.ok(await until(() => rust.audit[0]?.method === "setAlert" && rust.audit[0].outcome === "failed"));
    await assert.rejects(mobile.respond({ id: calls.at(-1).id, result: 1 }), (error) => error.code === "not-found", "an answered call cannot be answered twice");

    assert.deepEqual(await phone.request("surfaces.subscribe", { plugin: QUOTES, surface: "quotes" }), { watching: true });
    await assert.rejects(mobile.publish({ surface: "quotes", event: "crashed" }), (error) => error.code === "bad-params");
    const changed = new Promise((resolve) => phone.on("surfaces.changed", (data) => data.plugin === QUOTES && resolve(data)));
    assert.deepEqual(await mobile.publish({ surface: "quotes", event: "changed", data: { symbol: "ACME" } }), { delivered: 1 });
    assert.deepEqual(await changed, { plugin: QUOTES, surface: "quotes", event: "changed", data: { symbol: "ACME" } });
    assert.deepEqual(await phone.request("surfaces.unsubscribe", { plugin: QUOTES, surface: "quotes" }), { watching: false });
    assert.deepEqual(await mobile.publish({ surface: "quotes", event: "changed" }), { delivered: 0 });
    assert.deepEqual(await mobile.unregister({ surface: "alerts" }), { removed: true });

    phone.close();
    await call("setConfig", { enabled: false });
  } finally {
    delete globalThis.quotesPlugin;
    await host.stop();
  }
});

test("the phone clipboard skips sensitive entries, checks each level and caps images by link", async () => {
  const packed = await pack(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "clip-built"), packDir: join(scratch, "clip-packed") });
  const hostDir = join(scratch, "clip-host");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  const builtinsDir = join(scratch, "clip-builtins");
  writeGrantsBuiltin(builtinsDir);
  const port = await freePort();
  const rust = fakeRust();
  const host = await startHost({ dir: hostDir, builtins: builtinsDir, appVersion: "0.5.0", locale: "en", rpc: rust.rpc });
  const SIZES = { p1: 30 * 1024 * 1024, p2: 4 * 1024 * 1024, p3: 6 * 1024 * 1024 };
  const history = [
    { id: "p3", text: "", truncated: false, copiedAt: 7, favorite: false, masked: false, kind: "image", image: { width: 3000, height: 2000, bytes: SIZES.p3 } },
    { id: "p2", text: "", truncated: false, copiedAt: 6, favorite: false, masked: false, kind: "image", image: { width: 1200, height: 800, bytes: SIZES.p2 } },
    { id: "s1", text: "••••••", truncated: false, copiedAt: 5, favorite: false, masked: true, kind: "text" },
    { id: "p1", text: "", truncated: false, copiedAt: 4, favorite: false, masked: false, kind: "image", image: { width: 8000, height: 6000, bytes: SIZES.p1 } },
    { id: "s2", text: "", truncated: false, copiedAt: 3, favorite: false, masked: true, kind: "image", image: { width: 10, height: 10, bytes: 100 } },
    { id: "t1", text: "ship it", truncated: false, copiedAt: 2, favorite: false, masked: false, kind: "text" },
  ];
  const asked = [];
  const copied = [];
  try {
    const clipboard = host.ctx.services.provide(clipboardV1, {
      history: async ({ images } = {}) => ({ items: images ? history : history.filter((item) => item.kind === "text") }),
      image: async ({ id, size, maxBytes }) => {
        asked.push({ id, size, maxBytes });
        const item = history.find((entry) => entry.id === id && entry.kind === "image");
        if (!item) throw Object.assign(new Error("gone"), { code: "not-found" });
        if (item.masked) throw Object.assign(new Error("sensitive"), { code: "masked" });
        const bytes = size === "thumb" ? 2048 : SIZES[id];
        if (bytes > maxBytes) throw Object.assign(new Error("too big"), { code: "too-large" });
        return { id, size, mime: "image/png", width: 128, height: 85, bytes, data: "iVBORw==" };
      },
      copyText: async (params) => {
        copied.push(params);
        return { ok: true };
      },
      pasteText: async () => ({ ok: true }),
    });
    await host.settle();
    assert.ok(await until(() => host.status().find((entry) => entry.id === ID)?.state === "running"));
    const call = (method, params) => host.ctx.clients.call(ID, method, params);
    assert.equal((await call("setConfig", { enabled: true, port, discoverable: false })).running, true);
    const code = decodePairing((await call("startPairing")).pairing.code);
    const phone = new MobileClient({ identity: await createIdentity(), deviceId: "phone-clip", deviceName: "Bo's phone", desktop: code.desktop });
    await phone.connect([{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }], { pairingToken: code.token });
    const clip = (method, params) => phone.request("surfaces.call", { plugin: "builtin:clipboard", surface: "clipboard", method, params });

    for (const [method, params] of [["history"], ["image", { id: "p2" }], ["copyText", { text: "hi" }], ["pasteText", { text: "hi" }]]) {
      await assert.rejects(clip(method, params), (error) => error.code === "NOT_GRANTED", `${method} before any grant`);
    }
    await assert.rejects(phone.request("surfaces.subscribe", { plugin: "builtin:clipboard", surface: "clipboard" }), (error) => error.code === "NOT_GRANTED");
    assert.deepEqual(asked, []);

    rust.grant("builtin:clipboard", { read: true });
    const read = await clip("history", { limit: 20 });
    assert.deepEqual(read.items.map((item) => [item.id, item.kind]), [["p3", "image"], ["p2", "image"], ["p1", "image"], ["t1", "text"]]);
    assert.equal(read.hidden, 2);
    assert.deepEqual(read.items[1], { id: "p2", text: "", truncated: false, copiedAt: 6, favorite: false, kind: "image", image: { width: 1200, height: 800, bytes: SIZES.p2 } });
    assert.ok(!/s1|s2|••/.test(JSON.stringify(read)), "sensitive entries never reach the phone");
    assert.deepEqual(await clip("image", { id: "p2" }), { id: "p2", size: "thumb", mime: "image/png", width: 128, height: 85, bytes: 2048, data: "iVBORw==" });
    assert.deepEqual(asked.at(-1), { id: "p2", size: "thumb", maxBytes: DIRECT_THUMB_BYTES });
    assert.equal((await clip("image", { id: "p3", size: "original" })).bytes, SIZES.p3, "a 6 MB original comes over the LAN");
    await assert.rejects(clip("image", { id: "p1", size: "original" }), (error) => error.code === "TOO_LARGE", "over 20 MB is refused even on the LAN");
    await assert.rejects(clip("image", { id: "s2", size: "original" }), (error) => error.code === "NOT_FOUND", "a sensitive image is never sent");
    await assert.rejects(clip("image", { id: "p2", size: "poster" }), (error) => error.code === "BAD_PARAMS");
    await assert.rejects(clip("copyText", { text: "hi" }), (error) => error.code === "NOT_GRANTED", "read does not open write");
    assert.deepEqual(copied, []);

    rust.grant("builtin:clipboard", { read: true, write: true });
    assert.deepEqual(await clip("copyText", { text: "from the phone" }), { ok: true });
    assert.deepEqual(copied, [{ text: "from the phone" }]);
    await assert.rejects(clip("pasteText", { text: "hi" }), (error) => error.code === "NOT_GRANTED", "write does not open control");

    assert.deepEqual(await phone.request("surfaces.subscribe", { plugin: "builtin:clipboard", surface: "clipboard" }), { watching: true });
    const pushed = [];
    phone.on("surfaces.changed", (data) => data.event === "captured" && pushed.push(data.data));
    clipboard.emit("captured", { id: "s1", kind: "text", copiedAt: 5, bytes: 6, files: 0, masked: true });
    clipboard.emit("captured", { id: "f1", kind: "files", copiedAt: 8, bytes: 0, files: 2, masked: false });
    clipboard.emit("captured", { id: "p3", kind: "image", copiedAt: 7, bytes: SIZES.p3, files: 0, masked: false });
    assert.ok(await until(() => pushed.length > 0));
    assert.deepEqual(pushed[0], { id: "p3", kind: "image", copiedAt: 7, bytes: SIZES.p3, item: { id: "p3", text: "", truncated: false, copiedAt: 7, favorite: false, kind: "image", image: { width: 3000, height: 2000, bytes: SIZES.p3 } } });
    await new Promise((resolve) => setTimeout(resolve, 100));
    assert.equal(pushed.length, 1, "sensitive entries and files are not pushed");

    const surface = clipboardSurface(host.ctx.services.get(clipboardV1));
    const relay = { deviceId: "phone-clip", link: "relay" };
    assert.equal((await surface.methods.image.run({ id: "p2", size: "original" }, relay)).bytes, SIZES.p2);
    assert.equal(asked.at(-1).maxBytes, RELAY_ORIGINAL_BYTES);
    await assert.rejects(surface.methods.image.run({ id: "p3", size: "original" }, relay), (error) => error.code === "TOO_LARGE", "the relay caps originals at 5 MB");
    await surface.methods.image.run({ id: "p3" }, relay);
    assert.equal(asked.at(-1).maxBytes, RELAY_THUMB_BYTES);
    assert.equal(imageLimit(null, "original"), RELAY_ORIGINAL_BYTES, "an unknown link counts as the relay");
    assert.equal(imageLimit("tailscale", "original"), DIRECT_ORIGINAL_BYTES);

    phone.close();
    await call("setConfig", { enabled: false });
  } finally {
    await host.stop();
  }
});
