import assert from "node:assert/strict";
import { test } from "node:test";
import { generateCacheKey } from "../../../src/mobile/src/core/localCacheCrypto.ts";
import {
  ATTACHMENT_HEADER_BYTES,
  createDecryptedAttachmentSource,
  encryptAttachmentStream,
  expectedEncryptedSize,
  isEncryptedAttachmentHeader,
} from "../../../src/mobile/src/core/outboxAttachmentCrypto.ts";
import { createOutboxStore, OUTBOX_KEY_NAME } from "../../../src/mobile/src/core/outboxPersistence.ts";

function makeMemoryReader(bytes) {
  let closed = false;
  return {
    bytes: bytes.byteLength,
    isClosed: () => closed,
    async read(offset, length) {
      if (offset >= bytes.byteLength || length <= 0) return new Uint8Array(0);
      return bytes.subarray(offset, Math.min(bytes.byteLength, offset + length));
    },
    close() {
      closed = true;
    },
  };
}

function makeMemoryWriter() {
  const parts = [];
  let closed = false;
  return {
    isClosed: () => closed,
    async write(chunk) {
      parts.push(new Uint8Array(chunk));
    },
    close() {
      closed = true;
    },
    toBytes() {
      const total = parts.reduce((sum, item) => sum + item.byteLength, 0);
      const out = new Uint8Array(total);
      let cursor = 0;
      for (const part of parts) {
        out.set(part, cursor);
        cursor += part.byteLength;
      }
      return out;
    },
  };
}

test("Q-59: encryptAttachmentStream encrypts chunks with AES-256-GCM without plaintext leakage and round-trips arbitrary reads", async () => {
  const key = generateCacheKey();
  const chunkBytes = 4096;
  const marker = new TextEncoder().encode("TOP_SECRET_ATTACHMENT_MARKER_999");
  const plain = new Uint8Array(10_500);
  for (let i = 0; i < plain.byteLength; i += 1) plain[i] = (i * 31) & 0xff;
  plain.set(marker, 0);
  plain.set(marker, chunkBytes - 10);
  plain.set(marker, chunkBytes * 2 + 128);

  const writer = makeMemoryWriter();
  const res = await encryptAttachmentStream({
    attachmentId: "att-q59-1",
    keyBase64Url: key,
    source: makeMemoryReader(plain),
    sink: writer,
    chunkBytes,
  });

  const cipher = writer.toBytes();
  assert.equal(res.plainBytes, plain.byteLength);
  assert.equal(res.encryptedBytes, expectedEncryptedSize(plain.byteLength, chunkBytes));
  assert.equal(cipher.byteLength, res.encryptedBytes);
  assert.equal(isEncryptedAttachmentHeader(cipher), true);
  assert.equal(Buffer.from(cipher).includes(Buffer.from(marker)), false, "ciphertext must not contain plaintext marker");

  const identicalPlain = new Uint8Array(chunkBytes * 2);
  identicalPlain.fill(0x41);
  const dupWriter = makeMemoryWriter();
  await encryptAttachmentStream({
    attachmentId: "att-q59-dup",
    keyBase64Url: key,
    source: makeMemoryReader(identicalPlain),
    sink: dupWriter,
    chunkBytes,
  });
  const dupCipher = dupWriter.toBytes();
  const frameSize = 12 + chunkBytes + 16;
  const frame0 = dupCipher.subarray(ATTACHMENT_HEADER_BYTES, ATTACHMENT_HEADER_BYTES + frameSize);
  const frame1 = dupCipher.subarray(ATTACHMENT_HEADER_BYTES + frameSize, ATTACHMENT_HEADER_BYTES + frameSize * 2);
  assert.equal(Buffer.from(frame0).equals(Buffer.from(frame1)), false, "each chunk must use a fresh random IV");

  const rawReader = makeMemoryReader(cipher);
  const source = await createDecryptedAttachmentSource({
    attachmentId: "att-q59-1",
    name: "report.pdf",
    keyBase64Url: key,
    raw: rawReader,
  });
  assert.equal(source.name, "report.pdf");
  assert.equal(source.bytes, plain.byteLength);

  const crossBoundary = await source.read(chunkBytes - 10, 64);
  assert.deepEqual(crossBoundary, plain.subarray(chunkBytes - 10, chunkBytes - 10 + 64));

  const reconstructed = new Uint8Array(plain.byteLength);
  let pos = 0;
  while (pos < plain.byteLength) {
    const piece = await source.read(pos, Math.min(1500, plain.byteLength - pos));
    assert.ok(piece.byteLength > 0);
    reconstructed.set(piece, pos);
    pos += piece.byteLength;
  }
  assert.deepEqual(reconstructed, plain);
  source.close?.();
  assert.equal(rawReader.isClosed(), true);
});

test("Q-59: zero-byte attachment is authenticated and rejects tampered tags", async () => {
  const key = generateCacheKey();
  const writer = makeMemoryWriter();
  const res = await encryptAttachmentStream({
    attachmentId: "att-empty",
    keyBase64Url: key,
    source: makeMemoryReader(new Uint8Array(0)),
    sink: writer,
    chunkBytes: 4096,
  });

  const cipher = writer.toBytes();
  assert.equal(res.plainBytes, 0);
  assert.equal(cipher.byteLength, expectedEncryptedSize(0, 4096));

  const source = await createDecryptedAttachmentSource({
    attachmentId: "att-empty",
    name: "empty.txt",
    keyBase64Url: key,
    raw: makeMemoryReader(cipher),
  });
  assert.equal(source.bytes, 0);
  assert.deepEqual(await source.read(0, 0), new Uint8Array(0));

  const tampered = new Uint8Array(cipher);
  tampered[tampered.byteLength - 1] ^= 0xff;
  await assert.rejects(
    () =>
      createDecryptedAttachmentSource({
        attachmentId: "att-empty",
        name: "empty.txt",
        keyBase64Url: key,
        raw: makeMemoryReader(tampered),
      }),
    /FAILED|corrupt|decrypt/i,
  );
});

test("Q-59: tampered ciphertext, AAD attachmentId mismatch, wrong key, missing key, and truncation fail cleanly", async () => {
  const key = generateCacheKey();
  const otherKey = generateCacheKey();
  const plain = new TextEncoder().encode("sensitive screenshot bytes ".repeat(300));
  const writer = makeMemoryWriter();
  await encryptAttachmentStream({
    attachmentId: "att-origin",
    keyBase64Url: key,
    source: makeMemoryReader(plain),
    sink: writer,
    chunkBytes: 2048,
  });
  const cipher = writer.toBytes();

  const flipped = new Uint8Array(cipher);
  flipped[ATTACHMENT_HEADER_BYTES + 20] ^= 0x01;
  const tamperedSrc = await createDecryptedAttachmentSource({
    attachmentId: "att-origin",
    name: "shot.png",
    keyBase64Url: key,
    raw: makeMemoryReader(flipped),
  });
  await assert.rejects(() => tamperedSrc.read(0, 128));

  const wrongIdSrc = await createDecryptedAttachmentSource({
    attachmentId: "att-transplanted",
    name: "shot.png",
    keyBase64Url: key,
    raw: makeMemoryReader(cipher),
  });
  await assert.rejects(() => wrongIdSrc.read(0, 128));

  const wrongKeySrc = await createDecryptedAttachmentSource({
    attachmentId: "att-origin",
    name: "shot.png",
    keyBase64Url: otherKey,
    raw: makeMemoryReader(cipher),
  });
  await assert.rejects(() => wrongKeySrc.read(0, 128));

  await assert.rejects(
    () =>
      createDecryptedAttachmentSource({
        attachmentId: "att-origin",
        name: "shot.png",
        keyBase64Url: null,
        raw: makeMemoryReader(cipher),
      }),
    { code: "LOCAL_FILE_MISSING" },
  );

  await assert.rejects(
    () =>
      createDecryptedAttachmentSource({
        attachmentId: "att-origin",
        name: "shot.png",
        keyBase64Url: key,
        raw: makeMemoryReader(cipher.subarray(0, cipher.byteLength - 1)),
      }),
    { code: "FAILED" },
  );
});

test("Q-59: legacy unencrypted staged attachment falls back cleanly only when allowLegacyPlaintext is true", async () => {
  const legacyBytes = new TextEncoder().encode("legacy-plaintext-png-bytes");
  const allowed = await createDecryptedAttachmentSource({
    attachmentId: "att-legacy",
    name: "old.png",
    keyBase64Url: null,
    raw: makeMemoryReader(legacyBytes),
    allowLegacyPlaintext: true,
  });
  assert.equal(allowed.bytes, legacyBytes.byteLength);
  assert.deepEqual(await allowed.read(0, legacyBytes.byteLength), legacyBytes);

  await assert.rejects(
    () =>
      createDecryptedAttachmentSource({
        attachmentId: "att-legacy",
        name: "old.png",
        keyBase64Url: generateCacheKey(),
        raw: makeMemoryReader(legacyBytes),
        allowLegacyPlaintext: false,
      }),
    { code: "FAILED" },
  );
});

test("Q-59: outboxStore.ensureKey respects keychain read errors and preserves key while staged attachments are pending", async () => {
  const keys = new Map();
  let encrypted = null;
  let failReadKey = false;
  let pendingStaged = false;
  let keyWrites = 0;

  const store = createOutboxStore({
    canRemoveKeyOnEmpty: () => !pendingStaged,
    readEncrypted: async () => encrypted,
    writeEncrypted: async (content) => {
      encrypted = content;
    },
    deleteEncrypted: async () => {
      encrypted = null;
    },
    readLegacy: async () => null,
    deleteLegacy: async () => undefined,
    readKey: async (name) => {
      if (failReadKey) throw new Error("errSecInteractionNotAllowed");
      return keys.get(name) ?? null;
    },
    writeKey: async (name, value) => {
      keyWrites += 1;
      keys.set(name, value);
    },
    removeKey: async (name) => {
      keys.delete(name);
    },
  });

  const key = await store.ensureKey();
  assert.ok(key);
  assert.equal(keyWrites, 1);

  failReadKey = true;
  assert.equal(await store.ensureKey(), null);
  assert.equal(keyWrites, 1, "ensureKey must not overwrite key when keychain read throws");
  failReadKey = false;

  pendingStaged = true;
  await store.write([]);
  assert.equal(keys.get(OUTBOX_KEY_NAME), key, "key must stay alive while staged attachments are pending submit");

  pendingStaged = false;
  await store.write([]);
  assert.equal(keys.has(OUTBOX_KEY_NAME), false, "key must be removed once staged attachments are gone and queue is empty");
});
