import assert from "node:assert/strict";
import { test } from "node:test";
import { createFakeAttachments } from "../../../scripts/mobile/fake-desktop/attachments.mjs";
import { createExpoImageResizer } from "../../../src/mobile/src/core/sessionAttachmentResize.ts";
import {
  ATTACHMENT_DIRECT_MAX_BYTES,
  ATTACHMENT_IMAGE_JPEG_QUALITY,
  ATTACHMENT_IMAGE_MAX_SIDE,
  ATTACHMENT_RELAY_MAX_BYTES,
  classifyPickerError,
  findOversizedAttachment,
  isGifAttachment,
  preparePickedAttachment,
  replaceFileExtension,
  validateAttachmentsToAdd,
} from "../../../src/mobile/src/core/sessionAttachments.ts";

function makeFakeManipulator(behavior) {
  const calls = [];
  const released = [];
  const mod = {
    manipulate(source, options) {
      const resizeOps = [];
      calls.push({ source, options, resizeOps });
      const ctx = {
        resize(size) {
          resizeOps.push(size);
          return ctx;
        },
        async renderAsync() {
          const rendered = behavior.render(source, options, resizeOps);
          const img = {
            width: rendered.width,
            height: rendered.height,
            async saveAsync(saveOptions) {
              calls.push({ saveOptions });
              if (behavior.saveError) throw behavior.saveError;
              return behavior.save(rendered, saveOptions);
            },
            release() {
              released.push(`image:${rendered.width}x${rendered.height}`);
            },
          };
          return img;
        },
        release() {
          released.push(typeof source === "string" ? `ctx:${source}` : "ctx:ref");
        },
      };
      return ctx;
    },
  };
  return { mod, calls, released };
}

test("createExpoImageResizer scales >2048px images to maxSide 2048 JPEG 0.85 and releases native handles", async () => {
  const fake = makeFakeManipulator({
    render: (_source, _options, resizeOps) => ({
      width: resizeOps[0]?.width ?? 4032,
      height: resizeOps[0]?.height ?? 3024,
    }),
    save: (rendered) => ({ uri: "file:///cache/resized-1.jpg", width: rendered.width, height: rendered.height }),
  });
  const resizer = createExpoImageResizer({
    getModule: () => fake.mod,
    readFileBytes: () => 410_000,
  });

  const prepared = await preparePickedAttachment(
    {
      id: "d1",
      uri: "file:///photos/IMG_9001.PNG",
      name: "IMG_9001.PNG",
      bytes: 9_500_000,
      mime: "image/png",
      kind: "image",
      width: 4032,
      height: 3024,
    },
    resizer,
    { maxBytes: ATTACHMENT_RELAY_MAX_BYTES },
  );

  assert.equal(prepared.uri, "file:///cache/resized-1.jpg");
  assert.equal(prepared.name, "IMG_9001.jpg");
  assert.equal(prepared.mime, "image/jpeg");
  assert.equal(prepared.bytes, 410_000);
  assert.equal(prepared.width, ATTACHMENT_IMAGE_MAX_SIDE);
  assert.equal(prepared.height, 1536);
  assert.deepEqual(fake.calls[0].options, { maxWidth: 2048, maxHeight: 2048 });
  assert.deepEqual(fake.calls[0].resizeOps, [{ width: 2048, height: 1536 }]);
  assert.deepEqual(fake.calls[1].saveOptions, { format: "jpeg", compress: ATTACHMENT_IMAGE_JPEG_QUALITY });
  assert.deepEqual(fake.released, ["image:2048x1536", "ctx:file:///photos/IMG_9001.PNG"]);
});

test("preparePickedAttachment downsizes unknown-dimension Files images with second-pass guard when loader ignores maxWidth", async () => {
  const fake = makeFakeManipulator({
    render: (source, _options, resizeOps) => {
      if (typeof source === "string") return { width: 3000, height: 4000 };
      return { width: resizeOps[0].width, height: resizeOps[0].height };
    },
    save: (rendered) => ({ uri: "file:///cache/files-scaled.jpg", width: rendered.width, height: rendered.height }),
  });
  const resizer = createExpoImageResizer({
    getModule: () => fake.mod,
    readFileBytes: () => 520_000,
  });

  const prepared = await preparePickedAttachment(
    {
      id: "d2",
      uri: "file:///docs/scan.png",
      name: "scan.png",
      bytes: 7_200_000,
      mime: "image/png",
      kind: "image",
    },
    resizer,
    { maxBytes: ATTACHMENT_RELAY_MAX_BYTES },
  );

  assert.equal(prepared.uri, "file:///cache/files-scaled.jpg");
  assert.equal(prepared.name, "scan.jpg");
  assert.equal(prepared.width, 1536);
  assert.equal(prepared.height, 2048);
  assert.equal(prepared.bytes, 520_000);
  assert.deepEqual(fake.released, ["image:1536x2048", "ctx:ref", "image:3000x4000", "ctx:file:///docs/scan.png"]);
});

test("preparePickedAttachment keeps smaller original for small Files PNG, compresses oversized PNG, skips GIF, and cleans temp file", async () => {
  const deleted = [];
  const smallFake = makeFakeManipulator({
    render: () => ({ width: 800, height: 600 }),
    save: (rendered) => ({ uri: "file:///cache/bigger.jpg", width: rendered.width, height: rendered.height }),
  });
  const smallResizer = createExpoImageResizer({
    getModule: () => smallFake.mod,
    readFileBytes: () => 45_000,
  });

  const small = await preparePickedAttachment(
    { id: "d3", uri: "file:///docs/diagram.png", name: "diagram.png", bytes: 12_000, mime: "image/png", kind: "image" },
    smallResizer,
    { maxBytes: ATTACHMENT_DIRECT_MAX_BYTES, cleanupUri: (uri) => deleted.push(uri) },
  );
  assert.equal(small.uri, "file:///docs/diagram.png");
  assert.equal(small.bytes, 12_000);
  assert.equal(small.width, 800);
  assert.equal(small.height, 600);
  assert.deepEqual(deleted, ["file:///cache/bigger.jpg"]);

  const bigPngFake = makeFakeManipulator({
    render: () => ({ width: 1600, height: 1200 }),
    save: (rendered) => ({ uri: "file:///cache/compressed.jpg", width: rendered.width, height: rendered.height }),
  });
  const bigPngResizer = createExpoImageResizer({
    getModule: () => bigPngFake.mod,
    readFileBytes: () => 350_000,
  });
  const compressed = await preparePickedAttachment(
    { id: "d4", uri: "file:///docs/huge.png", name: "huge.png", bytes: 8_000_000, mime: "image/png", kind: "image", width: 1600, height: 1200 },
    bigPngResizer,
    { maxBytes: ATTACHMENT_RELAY_MAX_BYTES },
  );
  assert.equal(compressed.uri, "file:///cache/compressed.jpg");
  assert.equal(compressed.bytes, 350_000);

  let gifCalled = false;
  const gif = await preparePickedAttachment(
    { id: "d5", uri: "file:///docs/anim.gif", name: "anim.gif", bytes: 900_000, mime: "image/gif", kind: "image", width: 2400, height: 1200 },
    async () => {
      gifCalled = true;
      throw new Error("should not run");
    },
  );
  assert.equal(gifCalled, false);
  assert.equal(gif.uri, "file:///docs/anim.gif");
  assert.equal(isGifAttachment("image/gif", "a.bin", ""), true);
  assert.equal(replaceFileExtension("IMG_001.HEIC", ".jpg"), "IMG_001.jpg");
  assert.equal(replaceFileExtension("photo", "jpg"), "photo.jpg");
});

test("missing native manipulator and save failures degrade cleanly and release handles", async () => {
  const missingResizer = createExpoImageResizer({
    getModule: () => null,
    readFileBytes: () => 100,
  });
  const raw = { id: "d6", uri: "file:///big.jpg", name: "big.jpg", bytes: ATTACHMENT_RELAY_MAX_BYTES + 10, mime: "image/jpeg", kind: "image", width: 4000, height: 3000 };
  const degraded = await preparePickedAttachment(raw, missingResizer, { maxBytes: ATTACHMENT_RELAY_MAX_BYTES });
  assert.equal(degraded.uri, raw.uri);
  assert.equal(degraded.bytes, raw.bytes);

  const checked = validateAttachmentsToAdd([], [degraded], ATTACHMENT_RELAY_MAX_BYTES);
  assert.equal(checked.accepted.length, 0);
  assert.equal(checked.rejectedTooLarge?.name, "big.jpg");

  const errFake = makeFakeManipulator({
    render: () => ({ width: 2048, height: 1536 }),
    saveError: new Error("disk full"),
  });
  const failingResizer = createExpoImageResizer({
    getModule: () => errFake.mod,
    readFileBytes: () => 100,
  });
  const afterError = await preparePickedAttachment(raw, failingResizer, { maxBytes: ATTACHMENT_RELAY_MAX_BYTES });
  assert.equal(afterError.uri, raw.uri);
  assert.deepEqual(errFake.released, ["image:2048x1536", "ctx:file:///big.jpg"]);

  const deleted = [];
  const badStatFake = makeFakeManipulator({
    render: () => ({ width: 2048, height: 1536 }),
    save: (rendered) => ({ uri: "file:///cache/orphan.jpg", width: rendered.width, height: rendered.height }),
  });
  const badStatResizer = createExpoImageResizer({
    getModule: () => badStatFake.mod,
    readFileBytes: () => null,
    deleteFile: (uri) => deleted.push(uri),
  });
  const afterBadStat = await preparePickedAttachment(raw, badStatResizer);
  assert.equal(afterBadStat.uri, raw.uri);
  assert.deepEqual(deleted, ["file:///cache/orphan.jpg"]);
});

test("classifyPickerError, unreadable sizes, and link-downgrade oversize checks behave accurately", () => {
  assert.equal(classifyPickerError("file", { code: "ERR_CANCELED", message: "User canceled" }), "cancelled");
  assert.equal(classifyPickerError("album", new Error("Photo library permission denied")), "photoDenied");
  assert.equal(classifyPickerError("camera", new Error("Camera access not authorized")), "cameraDenied");
  assert.equal(classifyPickerError("camera", new Error("Camera not available on simulator")), "cameraUnavailable");
  assert.equal(classifyPickerError("file", new Error("EIO read failed")), "failed");

  const unreadable = { id: "u1", uri: "file:///ghost.pdf", name: "ghost.pdf", bytes: -1, mime: "application/pdf", kind: "file" };
  const okFile = { id: "u2", uri: "file:///ok.txt", name: "ok.txt", bytes: 1200, mime: "text/plain", kind: "file" };
  const bigFile = { id: "u3", uri: "file:///movie.bin", name: "movie.bin", bytes: 10 * 1024 * 1024, mime: "application/octet-stream", kind: "file" };

  const res = validateAttachmentsToAdd([], [unreadable, okFile], ATTACHMENT_DIRECT_MAX_BYTES);
  assert.deepEqual(res.accepted.map((item) => item.id), ["u2"]);
  assert.equal(res.rejectedUnreadable?.id, "u1");
  assert.equal(res.rejectedTooLarge, null);

  assert.equal(findOversizedAttachment([okFile, bigFile], ATTACHMENT_DIRECT_MAX_BYTES), null);
  assert.equal(findOversizedAttachment([okFile, bigFile], ATTACHMENT_RELAY_MAX_BYTES)?.id, "u3");
});

test("fake-desktop enforces 5 MiB relay limit and 20 MiB direct limit on control.uploadStart", () => {
  const fake = createFakeAttachments({ attachmentsLog: [] });
  assert.throws(
    () =>
      fake.start(
        { provider: "claudeCode", sessionId: "s-need", name: "big.bin", bytes: ATTACHMENT_RELAY_MAX_BYTES + 1 },
        { deviceId: "phone-a", session: { link: { kind: "relay" } } },
      ),
    (error) => error.code === "TOO_LARGE",
  );
  const direct = fake.start(
    { provider: "claudeCode", sessionId: "s-need", name: "big.bin", bytes: ATTACHMENT_RELAY_MAX_BYTES + 1 },
    { deviceId: "phone-a", session: { link: { kind: "lan" } } },
  );
  assert.equal(direct.maxBytes, ATTACHMENT_DIRECT_MAX_BYTES);
  fake.cancel({ upload: direct.upload }, { deviceId: "phone-a" });
});
