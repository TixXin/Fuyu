import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { desktopDirName, desktopKeyName } from "../../../src/mobile/src/core/localCacheCrypto.ts";
import { createLocalCache } from "../../../src/mobile/src/core/localCacheEngine.ts";
import { createOutboxStore, OUTBOX_KEY_NAME } from "../../../src/mobile/src/core/outboxPersistence.ts";
import { createFsBackend, createMemoryKeys, makeMessage, makeSession } from "./localCacheFixture.mjs";

const SAMPLE_ENTRY = {
  id: "q57-entry-1",
  desktopId: "desk-q57",
  provider: "claudeCode",
  sessionId: "sess-q57",
  params: {
    text: "KEEP_THIS_OUTBOX_SECRET_SAFE",
    provider: "claudeCode",
    sessionId: "sess-q57",
    clientId: "q57-entry-1",
    allowForegroundFallback: false,
  },
  createdAt: 1734300000000,
  state: "queued",
};

function makeFaultyOutboxBackend(options = {}) {
  const keys = new Map();
  let encrypted = null;
  let legacy = options.legacy ?? null;
  let failKeyRead = false;
  let keyWrites = 0;
  let encryptedDeletes = 0;

  const backend = {
    async readEncrypted() {
      return encrypted;
    },
    async writeEncrypted(content) {
      encrypted = content;
    },
    async deleteEncrypted() {
      encryptedDeletes += 1;
      encrypted = null;
    },
    async readLegacy() {
      return legacy;
    },
    async deleteLegacy() {
      legacy = null;
    },
    async readKey(name) {
      if (failKeyRead) throw new Error("errSecInteractionNotAllowed");
      return keys.get(name) ?? null;
    },
    async writeKey(name, value) {
      keyWrites += 1;
      keys.set(name, value);
    },
    async removeKey(name) {
      keys.delete(name);
    },
  };

  return {
    backend,
    keys,
    setFailKeyRead: (value) => {
      failKeyRead = value;
    },
    getEncrypted: () => encrypted,
    getLegacy: () => legacy,
    getKeyWrites: () => keyWrites,
    getEncryptedDeletes: () => encryptedDeletes,
  };
}

function wrapFaultyKeys(base, shouldFail) {
  let writes = 0;
  return {
    map: base.map,
    writeCount: () => writes,
    resetWriteCount: () => {
      writes = 0;
    },
    async read(name) {
      if (shouldFail(name)) throw new Error("errSecInteractionNotAllowed");
      return base.read(name);
    },
    async write(name, value) {
      writes += 1;
      return base.write(name, value);
    },
    async remove(name) {
      return base.remove(name);
    },
  };
}

test("Q-57 outbox: keychain read error never overwrites key or deletes ciphertext on read, write, or empty write", async () => {
  const mem = makeFaultyOutboxBackend();
  const store = createOutboxStore(mem.backend);

  await store.write([SAMPLE_ENTRY]);
  const originalKey = mem.keys.get(OUTBOX_KEY_NAME);
  const originalCiphertext = mem.getEncrypted();
  const writesBefore = mem.getKeyWrites();
  assert.ok(originalKey);
  assert.ok(originalCiphertext);

  mem.setFailKeyRead(true);

  assert.deepEqual(await store.read(), []);
  assert.equal(mem.getKeyWrites(), writesBefore);
  assert.equal(mem.keys.get(OUTBOX_KEY_NAME), originalKey);
  assert.equal(mem.getEncrypted(), originalCiphertext);

  const replacement = { ...SAMPLE_ENTRY, id: "q57-entry-2", params: { ...SAMPLE_ENTRY.params, text: "NEW_MSG" } };
  await store.write([replacement]);
  assert.equal(mem.getKeyWrites(), writesBefore, "must not generate or overwrite keychain key when read fails");
  assert.equal(mem.keys.get(OUTBOX_KEY_NAME), originalKey);
  assert.equal(mem.getEncrypted(), originalCiphertext, "must not overwrite old ciphertext when keychain read fails");

  await store.write([]);
  assert.equal(mem.getEncryptedDeletes(), 0, "must not delete old ciphertext when keychain read fails");
  assert.equal(mem.getEncrypted(), originalCiphertext);

  mem.setFailKeyRead(false);
  assert.deepEqual(await store.read(), [SAMPLE_ENTRY]);
});

test("Q-57 outbox: keychain read error during legacy migration preserves legacy file until recovery", async () => {
  const mem = makeFaultyOutboxBackend({ legacy: JSON.stringify([SAMPLE_ENTRY]) });
  const store = createOutboxStore(mem.backend);

  mem.setFailKeyRead(true);
  await store.read();
  assert.equal(mem.getKeyWrites(), 0);
  assert.equal(mem.getEncrypted(), null);
  assert.notEqual(mem.getLegacy(), null, "legacy file must remain intact when keychain read fails");

  mem.setFailKeyRead(false);
  const migrated = await store.read();
  assert.deepEqual(migrated, [SAMPLE_ENTRY]);
  assert.equal(mem.getLegacy(), null);
  assert.ok(mem.getEncrypted());
});

test("Q-57 localCache: keychain read error skips reads, writes, and clipboard clears without rotating key or deleting ciphertext", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-q57-cache-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = createFsBackend(root);
  const baseKeys = createMemoryKeys();
  let failKeyRead = false;
  const keys = wrapFaultyKeys(baseKeys, () => failKeyRead);
  const cache = createLocalCache({ files, keys, isDemo: () => false, now: () => 1_700_000_000_000 });

  await cache.saveSessions("desk-A", [makeSession("s-1", "Alpha Session")]);
  await cache.saveTranscript("desk-A", "claudeCode", "s-1", [makeMessage(1, "Alpha Secret")], false);
  await cache.saveClipboard(
    "desk-A",
    [{ id: "c-1", text: "Alpha Clip", truncated: false, copiedAt: 1_700_000_000_000, favorite: false, kind: "text" }],
    0,
  );

  const keyNameA = await desktopKeyName("desk-A");
  const dirA = await desktopDirName("desk-A");
  const originalKey = keys.map.get(keyNameA);
  const originalSessionsRaw = readFileSync(join(root, dirA, "sessions.enc"), "utf8");
  const originalClipRaw = readFileSync(join(root, dirA, "clipboard.enc"), "utf8");
  keys.resetWriteCount();

  failKeyRead = true;

  assert.equal(await cache.readSessions("desk-A"), null);
  assert.equal(await cache.readTranscript("desk-A", "claudeCode", "s-1"), null);
  assert.equal(await cache.readClipboard("desk-A"), null);

  await cache.saveSessions("desk-A", [makeSession("s-2", "Overwrite Attempt")]);
  await cache.saveTranscript("desk-A", "claudeCode", "s-1", [makeMessage(2, "Overwrite Msg")], false);
  await cache.saveClipboard(
    "desk-A",
    [{ id: "c-2", text: "Overwrite Clip", truncated: false, copiedAt: 1_700_000_001_000, favorite: false, kind: "text" }],
    0,
  );
  await cache.saveClipboard("desk-A", [], 0);
  await cache.clearClipboard("desk-A");

  assert.equal(keys.writeCount(), 0, "must not write a new key when keychain read throws");
  assert.equal(keys.map.get(keyNameA), originalKey);
  assert.equal(readFileSync(join(root, dirA, "sessions.enc"), "utf8"), originalSessionsRaw);
  assert.equal(existsSync(join(root, dirA, "clipboard.enc")), true, "must not delete clipboard ciphertext when keychain read fails");
  assert.equal(readFileSync(join(root, dirA, "clipboard.enc"), "utf8"), originalClipRaw);

  failKeyRead = false;
  assert.equal((await cache.readSessions("desk-A"))?.sessions[0].title, "Alpha Session");
  assert.equal((await cache.readTranscript("desk-A", "claudeCode", "s-1"))?.messages[0].blocks[0].text, "Alpha Secret");
  assert.equal((await cache.readClipboard("desk-A"))?.items[0].text, "Alpha Clip");
});

test("Q-57 localCache: enforceSizeLimit skips desktop whose keychain key cannot be read instead of deleting its directory", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-q57-evict-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = createFsBackend(root);
  const baseKeys = createMemoryKeys();
  const lockedKeyName = await desktopKeyName("desk-locked");
  let failLockedKey = false;
  const keys = wrapFaultyKeys(baseKeys, (name) => failLockedKey && name === lockedKeyName);
  let clock = 1_700_000_000_000;
  const cache = createLocalCache({ files, keys, isDemo: () => false, now: () => (clock += 1000), maxTotalBytes: 4200 });

  await cache.saveSessions("desk-locked", [makeSession("s-locked", "Locked Session")]);
  await cache.saveTranscript("desk-locked", "claudeCode", "s-locked", [makeMessage(1, "Locked Secret")], false);

  const lockedDir = await desktopDirName("desk-locked");
  assert.equal(existsSync(join(root, lockedDir, "sessions.enc")), true);

  failLockedKey = true;
  const pad = "x".repeat(900);
  await cache.saveTranscript("desk-active", "codex", "a-1", [makeMessage(1, `A1 ${pad}`)], false);
  await cache.saveTranscript("desk-active", "codex", "a-2", [makeMessage(1, `A2 ${pad}`)], false);
  await cache.saveTranscript("desk-active", "codex", "a-3", [makeMessage(1, `A3 ${pad}`)], false);

  assert.equal(existsSync(join(root, lockedDir)), true, "enforceSizeLimit must not delete directory when keychain read fails");
  assert.equal(existsSync(join(root, lockedDir, "sessions.enc")), true);

  failLockedKey = false;
  assert.equal((await cache.readSessions("desk-locked"))?.sessions[0].title, "Locked Session");
  assert.equal((await cache.readTranscript("desk-locked", "claudeCode", "s-locked"))?.messages[0].blocks[0].text, "Locked Secret");
});
