import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createIdentity, decodePairing, MobileClient } from "../../../packages/mobile-client/src/index.mjs";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { clipboardV1 } from "../../../packages/plugin-services/src/index.mjs";
import { DIRECT_ORIGINAL_BYTES, RELAY_ORIGINAL_BYTES, clipboardOriginals, clipboardSurface } from "../../../plugins/v3/official/mobile-bridge/src/clipboardSurface.ts";
import { MAX_OPEN_ORIGINAL_BYTES } from "../../../plugins/v3/official/mobile-bridge/src/clipboardTransfer.ts";
import { CHUNK_BYTES, IDLE_MS, MAX_PER_DEVICE, RELAY_PACE_MS } from "../../../plugins/v3/official/mobile-bridge/src/shelfTransfer.ts";
import { fetchFile } from "../../../src/mobile/src/core/fileTransfer.ts";
import { fakeRust, freePort, until, writeGrantsBuiltin } from "./surface-harness.mjs";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/mobile-bridge", import.meta.url));
const ID = "@fuyu/mobile-bridge";
const CLIP = { plugin: "builtin:clipboard", surface: "clipboard" };
const CLIP_FETCH = { open: "imageOpen", chunk: "imageChunk", done: "imageDone" };
const scratch = mkdtempSync(join(tmpdir(), "fuyu-mobile-clip-original-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const PICTURES = { big: randomBytes(300 * 1024 + 77), huge: randomBytes(6 * 1024 * 1024), small: randomBytes(4000) };

function fakeClipboard() {
  const asked = [];
  return {
    asked,
    service: {
      history: async () => ({ items: [] }),
      image: async ({ id, size, maxBytes }) => {
        asked.push({ id, size, maxBytes });
        const bytes = PICTURES[id];
        if (!bytes) throw Object.assign(new Error("gone"), { code: "not-found" });
        if (bytes.length > maxBytes) throw Object.assign(new Error("too big"), { code: "too-large" });
        return { id, size, mime: "image/png", width: 640, height: 480, bytes: bytes.length, data: bytes.toString("base64") };
      },
      copyText: async () => ({ ok: true }),
      pasteText: async () => ({ ok: true }),
      copyImage: async () => ({ ok: true, id: "img-1", width: 1, height: 1 }),
      setFavorite: async ({ id, favorite }) => ({ ok: true, id, favorite }),
      remove: async ({ id }) => ({ ok: true, id }),
    },
  };
}

function memorySink() {
  const parts = [];
  let state = "open";
  return {
    bytes: () => Buffer.concat(parts),
    state: () => state,
    open: async () => ({
      write: async (data) => void parts.push(Buffer.from(data)),
      finish: async () => ((state = "done"), "memory://done"),
      abort: () => void (state = "aborted"),
    }),
  };
}

test("clipboard originals bigger than one frame come to the phone in chunks over the LAN", async () => {
  const packed = await pack(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "built"), packDir: join(scratch, "packed") });
  const hostDir = join(scratch, "host");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  const builtinsDir = join(scratch, "builtins");
  writeGrantsBuiltin(builtinsDir);
  const port = await freePort();
  const rust = fakeRust();
  const clipboard = fakeClipboard();
  const host = await startHost({ dir: hostDir, builtins: builtinsDir, appVersion: "0.5.0", locale: "en", rpc: rust.rpc });
  try {
    host.ctx.services.provide(clipboardV1, clipboard.service);
    await host.settle();
    assert.ok(await until(() => host.status().find((entry) => entry.id === ID)?.state === "running"));
    const call = (method, params) => host.ctx.clients.call(ID, method, params);
    assert.equal((await call("setConfig", { enabled: true, port, discoverable: false })).running, true);
    const code = decodePairing((await call("startPairing")).pairing.code);
    const phone = new MobileClient({ identity: await createIdentity(), deviceId: "phone-clip-big", deviceName: "Di's phone", desktop: code.desktop });
    await phone.connect([{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }], { pairingToken: code.token });
    const clip = (method, params) => phone.request("surfaces.call", { ...CLIP, method, params });

    const listed = (await phone.request("surfaces.list")).surfaces.find((item) => item.plugin === CLIP.plugin);
    const levels = Object.fromEntries(listed.methods.map(({ name, level }) => [name, level]));
    assert.deepEqual([levels.imageOpen, levels.imageChunk, levels.imageDone], ["read", "read", "read"]);

    await assert.rejects(clip("imageOpen", { id: "big" }), (error) => error.code === "NOT_GRANTED");
    await assert.rejects(clip("imageChunk", { transfer: "x", index: 0 }), (error) => error.code === "NOT_GRANTED", "chunks check the level too");
    assert.deepEqual(clipboard.asked, []);

    rust.grant("builtin:clipboard", { read: true });
    assert.ok(PICTURES.big.length > 256 * 1024, "the picture is over one frame");
    await assert.rejects(clip("image", { id: "big", size: "original" }), (error) => error.code === "TOO_LARGE", "one frame is not enough for it");
    assert.equal((await clip("image", { id: "small", size: "original" })).bytes, PICTURES.small.length, "small originals still come in one frame");

    const sink = memorySink();
    const progress = [];
    const fetched = await fetchFile(clip, "big", sink.open, { methods: CLIP_FETCH, onProgress: (done) => progress.push(done) });
    assert.equal(fetched.bytes, PICTURES.big.length);
    assert.match(fetched.name, /^clipboard-big\.png$/);
    assert.ok(sink.bytes().equals(PICTURES.big), "the original arrives intact");
    assert.equal(progress.length, Math.ceil(PICTURES.big.length / CHUNK_BYTES));
    assert.equal(clipboard.asked.at(-1).maxBytes, DIRECT_ORIGINAL_BYTES);

    const started = await clip("imageOpen", { id: "huge" });
    assert.equal(started.paceMs, 0, "the LAN is not paced");
    assert.equal(started.bytes, PICTURES.huge.length);
    const first = await clip("imageChunk", { transfer: started.transfer, index: 0 });
    assert.equal(Buffer.from(first.data, "base64url").length, CHUNK_BYTES);
    await assert.rejects(clip("imageChunk", { transfer: started.transfer, index: started.chunks }), (error) => error.code === "BAD_PARAMS");
    assert.deepEqual(await clip("imageDone", { transfer: started.transfer }), { done: true });
    await assert.rejects(clip("imageChunk", { transfer: started.transfer, index: 1 }), (error) => error.code === "NOT_FOUND", "a finished transfer is gone");
    await assert.rejects(clip("imageOpen", { id: "nope" }), (error) => error.code === "NOT_FOUND");

    const abort = { aborted: false };
    const cut = memorySink();
    await assert.rejects(
      fetchFile(clip, "huge", cut.open, { methods: CLIP_FETCH, abort, onProgress: (done) => done >= CHUNK_BYTES * 2 && (abort.aborted = true) }),
      (error) => error.code === "CANCELLED",
    );
    assert.equal(cut.state(), "aborted");

    phone.close();
    await call("setConfig", { enabled: false });
  } finally {
    await host.stop();
  }
});

test("the relay paces clipboard originals, refuses ones over its cap and drops idle transfers", async () => {
  const clipboard = fakeClipboard();
  let now = 1000;
  const timed = clipboardOriginals(clipboard.service, () => now);
  const surface = clipboardSurface(clipboard.service, timed);
  const relay = { deviceId: "phone-r", link: "relay", name: "R" };
  const lan = { deviceId: "phone-r", link: "lan", name: "R" };

  const started = await surface.methods.imageOpen.run({ id: "big" }, relay);
  assert.equal(started.paceMs, RELAY_PACE_MS);
  assert.equal(clipboard.asked.at(-1).maxBytes, RELAY_ORIGINAL_BYTES);
  const parts = [];
  for (let index = 0; index < started.chunks; index += 1) {
    const chunk = surface.methods.imageChunk.run({ transfer: started.transfer, index }, relay);
    assert.equal(chunk.paceMs, RELAY_PACE_MS);
    parts.push(Buffer.from(chunk.data, "base64url"));
  }
  assert.ok(Buffer.concat(parts).equals(PICTURES.big), "the relay copy is intact too");
  surface.methods.imageDone.run({ transfer: started.transfer }, relay);

  await assert.rejects(surface.methods.imageOpen.run({ id: "huge" }, relay), (error) => error.code === "TOO_LARGE", "over 5 MB is refused on the relay");
  assert.equal(clipboard.asked.at(-1).maxBytes, RELAY_ORIGINAL_BYTES);

  const onLan = await surface.methods.imageOpen.run({ id: "huge" }, lan);
  assert.throws(() => surface.methods.imageChunk.run({ transfer: onLan.transfer, index: 0 }, relay), (error) => error.code === "TOO_LARGE", "dropping to the relay mid-way stops it");
  assert.throws(() => surface.methods.imageChunk.run({ transfer: onLan.transfer, index: 1 }, lan), (error) => error.code === "NOT_FOUND", "and the transfer is gone");

  const opened = [];
  for (let n = 0; n < MAX_PER_DEVICE; n += 1) opened.push(await surface.methods.imageOpen.run({ id: "small" }, relay));
  await assert.rejects(surface.methods.imageOpen.run({ id: "small" }, relay), (error) => error.code === "BUSY");
  assert.throws(() => surface.methods.imageChunk.run({ transfer: opened[0].transfer, index: 0 }, { ...relay, deviceId: "someone-else" }), (error) => error.code === "NOT_FOUND", "another phone cannot read it");

  now += IDLE_MS + 1;
  timed.sweep();
  assert.equal(timed.open.size, 0, "idle transfers are dropped");
  timed.stop();
});

test("originals held for every phone together stay under one cap, so several phones cannot fill the shared heap", async () => {
  const clipboard = fakeClipboard();
  let now = 1000;
  const timed = clipboardOriginals(clipboard.service, () => now);
  const surface = clipboardSurface(clipboard.service, timed);
  const fit = Math.floor(MAX_OPEN_ORIGINAL_BYTES / PICTURES.huge.length);
  assert.ok(fit > MAX_PER_DEVICE, "the cap is reached by several phones, not by one");
  const opened = [];
  for (let n = 0; n < fit; n += 1) {
    const phone = { deviceId: `phone-${Math.floor(n / MAX_PER_DEVICE)}`, link: "lan", name: "P" };
    opened.push({ phone, started: await surface.methods.imageOpen.run({ id: "huge" }, phone) });
  }
  const late = { deviceId: "phone-late", link: "lan", name: "L" };
  const asked = clipboard.asked.length;
  await assert.rejects(surface.methods.imageOpen.run({ id: "huge" }, late), (error) => error.code === "BUSY");
  assert.ok(timed.openBytes() <= MAX_OPEN_ORIGINAL_BYTES);
  assert.equal(clipboard.asked.length, asked + 1, "the refused image was read once and dropped");
  surface.methods.imageDone.run({ transfer: opened[0].started.transfer }, opened[0].phone);
  assert.equal((await surface.methods.imageOpen.run({ id: "huge" }, late)).bytes, PICTURES.huge.length, "finishing one makes room");
  now += IDLE_MS + 1;
  assert.equal((await surface.methods.imageOpen.run({ id: "small" }, late)).bytes, PICTURES.small.length, "idle transfers are swept before the cap is checked");
  assert.equal(timed.open.size, 1);
  timed.stop();
});

test("originals asked for at the same time are loaded one by one and never pass the limits", async () => {
  const clipboard = fakeClipboard();
  const { image } = clipboard.service;
  let loading = 0;
  let most = 0;
  clipboard.service.image = async (params) => {
    most = Math.max(most, (loading += 1));
    await new Promise((resolve) => setImmediate(resolve));
    try {
      return await image(params);
    } finally {
      loading -= 1;
    }
  };
  const timed = clipboardOriginals(clipboard.service, () => 1000);
  const surface = clipboardSurface(clipboard.service, timed);
  const open = (id, deviceId) => surface.methods.imageOpen.run({ id }, { deviceId, link: "lan", name: "P" });

  const same = await Promise.allSettled(Array.from({ length: MAX_PER_DEVICE + 1 }, () => open("small", "phone-a")));
  assert.deepEqual(same.map(({ status }) => status), [...Array(MAX_PER_DEVICE).fill("fulfilled"), "rejected"]);
  assert.equal(same.at(-1).reason.code, "BUSY");

  await assert.rejects(open("nope", "phone-b"), (error) => error.code === "NOT_FOUND");
  const many = await Promise.allSettled(Array.from({ length: 9 }, (_, n) => open("huge", `phone-${n}`)));
  assert.equal(most, 1, "only one original is decoded at a time");
  assert.equal(many.filter(({ status }) => status === "fulfilled").length, 6, "a failed load does not block the ones behind it");
  assert.ok(timed.openBytes() <= MAX_OPEN_ORIGINAL_BYTES);
  timed.stop();
});

test("a phone whose old transfers went idle can open a new one before the timer sweeps", async () => {
  const clipboard = fakeClipboard();
  let now = 1000;
  const timed = clipboardOriginals(clipboard.service, () => now);
  const surface = clipboardSurface(clipboard.service, timed);
  const phone = { deviceId: "phone-i", link: "lan", name: "I" };
  for (let n = 0; n < MAX_PER_DEVICE; n += 1) await surface.methods.imageOpen.run({ id: "small" }, phone);
  now += IDLE_MS + 1;
  assert.equal((await surface.methods.imageOpen.run({ id: "small" }, phone)).bytes, PICTURES.small.length);
  timed.stop();
});

test("turning the plugin off gives up the originals still waiting in line", async () => {
  const clipboard = fakeClipboard();
  const { image } = clipboard.service;
  let loads = 0;
  const timed = clipboardOriginals(clipboard.service, () => 1000);
  const surface = clipboardSurface(clipboard.service, timed);
  clipboard.service.image = async (params) => {
    loads += 1;
    timed.stop();
    return image(params);
  };
  const asked = await Promise.allSettled(["a", "b", "c"].map((deviceId) => surface.methods.imageOpen.run({ id: "small" }, { deviceId, link: "lan", name: "P" })));
  assert.deepEqual(asked.map(({ reason }) => reason?.code), ["UNAVAILABLE", "UNAVAILABLE", "UNAVAILABLE"]);
  assert.equal(loads, 1);
  assert.equal(timed.openBytes(), 0);
});
