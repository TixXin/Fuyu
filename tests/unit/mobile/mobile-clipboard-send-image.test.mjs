import assert from "node:assert/strict";
import { deflateSync } from "node:zlib";
import { test } from "node:test";
import { DIRECT_ORIGINAL_BYTES, RELAY_ORIGINAL_BYTES, clipboardSurface } from "../../../plugins/v3/official/mobile-bridge/src/clipboardSurface.ts";
import { MAX_UPLOAD_IMAGE_PIXELS, MAX_UPLOAD_IMAGE_SIDE } from "../../../plugins/v3/official/mobile-bridge/src/imageInspect.ts";
import { CHUNK_BYTES, IDLE_MS, MAX_PER_DEVICE, RELAY_PACE_MS } from "../../../plugins/v3/official/mobile-bridge/src/shelfTransfer.ts";
import { SurfaceHub } from "../../../plugins/v3/official/mobile-bridge/src/surfaces.ts";
import { createHandlers as createFakeHandlers, createState } from "../../../scripts/mobile/fake-desktop/handlers.mjs";
import { sendFile } from "../../../src/mobile/src/core/fileTransfer.ts";
import {
  CLIP_IMAGE_DIRECT_MAX_BYTES,
  CLIP_IMAGE_MAX_PIXELS,
  CLIP_IMAGE_MAX_SIDE,
  CLIP_IMAGE_RELAY_MAX_BYTES,
  CLIP_IMAGE_SEND_METHODS,
  canSendClipboardImage,
  clipImageErrorKey,
  clipboardImageLimit,
  normalizePickedImageMime,
  readImageHeaderDimensions,
  validatePickedImage,
} from "../../../src/mobile/src/core/clipboardImage.ts";
import { clipActionsEn } from "../../../src/mobile/src/i18n/clipActionsEn.ts";
import { clipActionsZh } from "../../../src/mobile/src/i18n/clipActionsZh.ts";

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

function makeJpeg(width, height) {
  const sof0 = Buffer.alloc(19);
  sof0[0] = 0xff;
  sof0[1] = 0xc0;
  sof0.writeUInt16BE(17, 2);
  sof0[4] = 8;
  sof0.writeUInt16BE(height, 5);
  sof0.writeUInt16BE(width, 7);
  sof0[9] = 3;
  return Buffer.concat([Buffer.from([0xff, 0xd8]), sof0, Buffer.from([0xff, 0xd9])]);
}

function memorySource(name, bytes) {
  return { name, bytes: bytes.length, read: async (offset, length) => bytes.subarray(offset, offset + length) };
}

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

test("mobile clipboard image validation enforces formats, size caps and matches bridge decode limits", () => {
  assert.equal(CLIP_IMAGE_MAX_SIDE, MAX_UPLOAD_IMAGE_SIDE);
  assert.equal(CLIP_IMAGE_MAX_PIXELS, MAX_UPLOAD_IMAGE_PIXELS);
  assert.equal(clipActionsZh.clipImageTooWide.includes("4096"), false);
  assert.equal(clipActionsEn.clipImageTooWide.includes("4096"), false);

  assert.equal(clipboardImageLimit(null, "lan"), CLIP_IMAGE_DIRECT_MAX_BYTES);
  assert.equal(clipboardImageLimit(null, "tailscale"), CLIP_IMAGE_DIRECT_MAX_BYTES);
  assert.equal(clipboardImageLimit(null, "relay"), CLIP_IMAGE_RELAY_MAX_BYTES);
  assert.equal(clipboardImageLimit(null, null), CLIP_IMAGE_RELAY_MAX_BYTES);
  assert.equal(clipboardImageLimit(8 * 1024 * 1024, "relay"), 8 * 1024 * 1024);

  assert.equal(normalizePickedImageMime("image/png", "a.png", "file:///a.png"), "image/png");
  assert.equal(normalizePickedImageMime("image/jpeg", "a.jpg", "file:///a.jpg"), "image/jpeg");
  assert.equal(normalizePickedImageMime("image/jpg", null, "file:///a.jpg"), "image/jpeg");
  assert.equal(normalizePickedImageMime(null, "photo.JPG", "file:///tmp/1"), "image/jpeg");
  assert.equal(normalizePickedImageMime("image/heic", "photo.heic", "file:///photo.heic"), null);
  assert.equal(normalizePickedImageMime("image/webp", "photo.webp", "file:///photo.webp"), null);

  assert.deepEqual(validatePickedImage({ mime: "image/png", bytes: 1024, width: 1920, height: 1080 }, CLIP_IMAGE_RELAY_MAX_BYTES), { ok: true, mime: "image/png" });
  assert.deepEqual(validatePickedImage({ mime: "image/jpeg", bytes: 2048, width: 5712, height: 4284 }, CLIP_IMAGE_RELAY_MAX_BYTES), { ok: true, mime: "image/jpeg" });
  assert.deepEqual(validatePickedImage({ mime: "image/jpeg", bytes: 2048, width: 8064, height: 6048 }, CLIP_IMAGE_RELAY_MAX_BYTES), { ok: true, mime: "image/jpeg" });
  assert.deepEqual(validatePickedImage({ mime: "image/heic", bytes: 1024, width: 800, height: 600 }, CLIP_IMAGE_RELAY_MAX_BYTES), { ok: false, reason: "unsupportedFormat" });
  assert.deepEqual(validatePickedImage({ mime: "image/jpeg", bytes: 0, width: 800, height: 600 }, CLIP_IMAGE_RELAY_MAX_BYTES), { ok: false, reason: "empty" });
  assert.deepEqual(validatePickedImage({ mime: "image/jpeg", bytes: CLIP_IMAGE_RELAY_MAX_BYTES + 1, width: 800, height: 600 }, CLIP_IMAGE_RELAY_MAX_BYTES), { ok: false, reason: "tooLarge" });
  assert.deepEqual(validatePickedImage({ mime: "image/jpeg", bytes: 1024, width: CLIP_IMAGE_MAX_SIDE + 1, height: 600 }, CLIP_IMAGE_RELAY_MAX_BYTES), { ok: false, reason: "tooWide" });
  assert.deepEqual(validatePickedImage({ mime: "image/png", bytes: 1024, width: 600, height: CLIP_IMAGE_MAX_SIDE + 1 }, CLIP_IMAGE_RELAY_MAX_BYTES), { ok: false, reason: "tooWide" });
  assert.deepEqual(validatePickedImage({ mime: "image/png", bytes: 1024, width: 10_000, height: 10_000 }, CLIP_IMAGE_RELAY_MAX_BYTES), { ok: false, reason: "tooWide" });

  assert.deepEqual(readImageHeaderDimensions(makePng(1234, 567)), { width: 1234, height: 567, mime: "image/png" });
  assert.deepEqual(readImageHeaderDimensions(makeJpeg(800, 600)), { width: 800, height: 600, mime: "image/jpeg" });
  assert.equal(readImageHeaderDimensions(Buffer.from("not an image")), null);

  assert.equal(canSendClipboardImage({ read: true, write: true, control: false }, true, ["history", "imagePut", "imagePutChunk", "imagePutDone", "imagePutCancel"]), true);
  assert.equal(canSendClipboardImage({ read: true, write: false, control: false }, true, ["history", "imagePut", "imagePutChunk", "imagePutDone", "imagePutCancel"]), false);
  assert.equal(canSendClipboardImage({ read: true, write: true, control: false }, false, ["history", "imagePut", "imagePutChunk", "imagePutDone", "imagePutCancel"]), false);
  assert.equal(canSendClipboardImage({ read: true, write: true, control: false }, true, ["history", "copyText"]), false);

  assert.equal(clipImageErrorKey("TOO_LARGE"), "clipImageTooLarge");
  assert.equal(clipImageErrorKey("UNSUPPORTED"), "clipFeatureUnsupported");
  assert.equal(clipImageErrorKey("NOT_DECLARED"), "clipFeatureUnsupported");
  assert.equal(clipImageErrorKey("NOT_GRANTED"), "clipNotGranted");
  assert.equal(clipImageErrorKey("BUSY"), "clipImageBusy");
  assert.equal(clipImageErrorKey("BAD_PARAMS"), "clipImageInvalid");
  assert.equal(clipImageErrorKey("NO_LINK"), "filesOffline");
});

test("read-only grant refuses clipboard image upload at protocol layer and write grant uploads PNG and JPEG intact", async () => {
  const copied = [];
  const clipboard = {
    history: async () => ({ items: [] }),
    image: async () => {
      throw Object.assign(new Error("gone"), { code: "not-found" });
    },
    copyText: async () => ({ ok: true }),
    pasteText: async () => ({ ok: true }),
    copyImage: async (params) => {
      copied.push(params);
      return { ok: true, id: `img-${copied.length}` };
    },
    on: () => () => undefined,
  };
  const stub = createGrantStub();
  const hub = new SurfaceHub(stub.client);
  hub.addBuiltin(clipboardSurface(clipboard));

  stub.set("builtin:clipboard", { read: true, write: false, control: false });
  await hub.refreshGrants();
  const call = (method, params, deviceId = "phone-a", link = "lan") =>
    hub.call({ plugin: "builtin:clipboard", surface: "clipboard", method, params }, deviceId, link);

  const hist = await call("history", { limit: 10 });
  assert.equal(hist.maxImageBytes, DIRECT_ORIGINAL_BYTES);
  const relayHist = await call("history", { limit: 10 }, "phone-a", "relay");
  assert.equal(relayHist.maxImageBytes, RELAY_ORIGINAL_BYTES);

  const png = makePng(640, 480);
  await assert.rejects(call("imagePut", { mime: "image/png", bytes: png.length, width: 640, height: 480 }), (err) => err.code === "NOT_GRANTED");
  await assert.rejects(call("imagePutChunk", { upload: "x", index: 0, data: "AA" }), (err) => err.code === "NOT_GRANTED");
  await assert.rejects(call("imagePutDone", { upload: "x" }), (err) => err.code === "NOT_GRANTED");
  await assert.rejects(call("imagePutCancel", { upload: "x" }), (err) => err.code === "NOT_GRANTED");
  assert.equal(copied.length, 0);

  stub.set("builtin:clipboard", { read: true, write: true, control: false });
  await hub.refreshGrants();

  const largePng = Buffer.concat([png, Buffer.alloc(CHUNK_BYTES * 2 + 123)]);
  const progress = [];
  await sendFile((m, p) => call(m, p), memorySource("shot.png", largePng), {
    methods: CLIP_IMAGE_SEND_METHODS,
    startParams: { mime: "image/png", bytes: largePng.length, width: 640, height: 480 },
    onProgress: (done, total) => progress.push([done, total]),
  });
  assert.equal(copied.length, 1);
  assert.equal(copied[0].mime, "image/png");
  assert.equal(copied[0].width, 640);
  assert.equal(copied[0].height, 480);
  assert.ok(Buffer.from(copied[0].data, "base64").equals(largePng));
  assert.equal(progress.at(-1)[0], largePng.length);

  const jpg = makeJpeg(1024, 768);
  await sendFile((m, p) => call(m, p), memorySource("photo.jpg", jpg), {
    methods: CLIP_IMAGE_SEND_METHODS,
    startParams: { mime: "image/jpeg", bytes: jpg.length, width: 1024, height: 768 },
  });
  assert.equal(copied.length, 2);
  assert.equal(copied[1].mime, "image/jpeg");
  assert.equal(copied[1].width, 1024);
  assert.equal(copied[1].height, 768);
  assert.ok(Buffer.from(copied[1].data, "base64").equals(jpg));
});

test("clipboard image upload rejects untrusted payloads, cross-device access, link downgrades, and unsupported desktops", async () => {
  let now = 1000;
  const clipboard = {
    history: async () => ({ items: [] }),
    image: async () => {
      throw Object.assign(new Error("gone"), { code: "not-found" });
    },
    copyText: async () => ({ ok: true }),
    pasteText: async () => ({ ok: true }),
    copyImage: async () => {
      throw Object.assign(new Error("clipboard/v1 declares no method copyImage"), { code: "no-method" });
    },
    on: () => () => undefined,
  };
  const stub = createGrantStub();
  stub.set("builtin:clipboard", { read: true, write: true, control: false });
  const hub = new SurfaceHub(stub.client);
  const surface = clipboardSurface(clipboard, undefined, undefined, () => now);
  hub.addBuiltin(surface);
  await hub.refreshGrants();
  const call = (method, params, deviceId = "phone-a", link = "lan") =>
    hub.call({ plugin: "builtin:clipboard", surface: "clipboard", method, params }, deviceId, link);

  await assert.rejects(call("imagePut", { mime: "image/heic", bytes: 100 }), (err) => err.code === "BAD_PARAMS");
  await assert.rejects(call("imagePut", { mime: "image/png", bytes: 0 }), (err) => err.code === "BAD_PARAMS");
  await assert.rejects(call("imagePut", { mime: "image/png", bytes: 100, width: 16385, height: 100 }), (err) => err.code === "BAD_PARAMS");
  await assert.rejects(call("imagePut", { mime: "image/png", bytes: 100, width: 10000, height: 10000 }), (err) => err.code === "BAD_PARAMS");
  await assert.rejects(call("imagePut", { mime: "image/png", bytes: RELAY_ORIGINAL_BYTES + 1 }, "phone-a", "relay"), (err) => err.code === "TOO_LARGE");
  await assert.rejects(call("imagePut", { mime: "image/png", bytes: DIRECT_ORIGINAL_BYTES + 1 }, "phone-a", "lan"), (err) => err.code === "TOO_LARGE");

  const spoofed = Buffer.from("<svg><script>alert(1)</script></svg>");
  const badStart = await call("imagePut", { mime: "image/png", bytes: spoofed.length });
  await call("imagePutChunk", { upload: badStart.upload, index: 0, data: spoofed.toString("base64url") });
  await assert.rejects(call("imagePutDone", { upload: badStart.upload }), (err) => err.code === "BAD_PARAMS");

  const hugeDimPng = makePng(20000, 100);
  const wideStart = await call("imagePut", { mime: "image/png", bytes: hugeDimPng.length });
  await call("imagePutChunk", { upload: wideStart.upload, index: 0, data: hugeDimPng.toString("base64url") });
  await assert.rejects(call("imagePutDone", { upload: wideStart.upload }), (err) => err.code === "BAD_PARAMS");

  const validPng = makePng(100, 100);
  const oldStart = await call("imagePut", { mime: "image/png", bytes: validPng.length });
  await call("imagePutChunk", { upload: oldStart.upload, index: 0, data: validPng.toString("base64url") });
  await assert.rejects(call("imagePutDone", { upload: oldStart.upload }), (err) => err.code === "UNSUPPORTED");

  const cross = await call("imagePut", { mime: "image/png", bytes: validPng.length }, "phone-a", "relay");
  assert.equal(cross.paceMs, RELAY_PACE_MS);
  await assert.rejects(call("imagePutChunk", { upload: cross.upload, index: 0, data: validPng.toString("base64url") }, "phone-b", "lan"), (err) => err.code === "NOT_FOUND");
  await call("imagePutCancel", { upload: cross.upload }, "phone-a", "relay");

  const lanBig = await call("imagePut", { mime: "image/png", bytes: RELAY_ORIGINAL_BYTES + 10 }, "phone-a", "lan");
  await assert.rejects(call("imagePutChunk", { upload: lanBig.upload, index: 0, data: Buffer.alloc(CHUNK_BYTES).toString("base64url") }, "phone-a", "relay"), (err) => err.code === "TOO_LARGE");

  const opened = [];
  for (let i = 0; i < MAX_PER_DEVICE; i += 1) opened.push(await call("imagePut", { mime: "image/png", bytes: 10 }, "phone-c", "lan"));
  await assert.rejects(call("imagePut", { mime: "image/png", bytes: 10 }, "phone-c", "lan"), (err) => err.code === "BUSY");
  now += IDLE_MS + 1;
  await call("imagePut", { mime: "image/png", bytes: 10 }, "phone-c", "lan");
});

test("fake-desktop supports chunked clipboard image upload and refuses when write is revoked", async () => {
  const captured = [];
  const state = createState("normal", "Fake Mac");
  const handlers = createFakeHandlers(state, {
    appended: () => undefined,
    closed: () => undefined,
    todos: () => undefined,
    clipboardCaptured: (item) => captured.push(item),
  });
  const call = (method, params) => handlers["surfaces.call"]({ plugin: "builtin:clipboard", surface: "clipboard", method, params }, {});

  const png = makePng(640, 360);
  await sendFile(call, memorySource("demo.png", png), {
    methods: CLIP_IMAGE_SEND_METHODS,
    startParams: { mime: "image/png", bytes: png.length, width: 640, height: 360 },
  });
  assert.equal(captured.length, 1);
  assert.equal(captured[0].kind, "image");
  assert.equal(captured[0].image.width, 640);
  const hist = await call("history", { limit: 10 });
  assert.equal(hist.items[0].id, captured[0].id);

  state.revoked.add("builtin:clipboard:write");
  await assert.rejects(call("imagePut", { mime: "image/png", bytes: png.length }), (err) => err.code === "NOT_GRANTED");
});
