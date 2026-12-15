import assert from "node:assert/strict";
import { test } from "node:test";
import { Outbox } from "../../../src/mobile/src/core/outbox.ts";
import {
  createOutboxStore,
  OUTBOX_AAD,
  OUTBOX_KEY_NAME,
} from "../../../src/mobile/src/core/outboxPersistence.ts";
import {
  pruneOrphanStageFiles,
  selectOrphanOutboxFileUris,
} from "../../../src/mobile/src/core/outboxAttachmentPrune.ts";
import { openCachePayload } from "../../../src/mobile/src/core/localCacheCrypto.ts";

function makeMemoryBackend(options = {}) {
  const keys = new Map();
  let encrypted = null;
  let legacy = options.legacy ?? null;
  let activeWrites = 0;
  let maxConcurrentWrites = 0;
  const writeLog = [];
  const writeDelayMs = options.writeDelayMs ?? 0;

  const backend = {
    async readEncrypted() {
      return encrypted;
    },
    async writeEncrypted(content) {
      activeWrites += 1;
      maxConcurrentWrites = Math.max(maxConcurrentWrites, activeWrites);
      writeLog.push({ event: "start", len: content.length });
      if (writeDelayMs > 0) await new Promise((resolve) => setTimeout(resolve, writeDelayMs));
      encrypted = content;
      writeLog.push({ event: "end", len: content.length });
      activeWrites -= 1;
    },
    async deleteEncrypted() {
      encrypted = null;
    },
    async readLegacy() {
      return legacy;
    },
    async deleteLegacy() {
      legacy = null;
    },
    async readKey(name) {
      return keys.get(name) ?? null;
    },
    async writeKey(name, value) {
      keys.set(name, value);
    },
    async removeKey(name) {
      keys.delete(name);
    },
  };

  return {
    backend,
    keys,
    getEncrypted: () => encrypted,
    setEncrypted: (value) => {
      encrypted = value;
    },
    getLegacy: () => legacy,
    getMaxConcurrentWrites: () => maxConcurrentWrites,
    writeLog,
  };
}

const SAMPLE_ENTRIES = [
  {
    id: "outbox-001",
    desktopId: "desk-secret-99",
    provider: "claudeCode",
    sessionId: "sess-alpha-77",
    params: {
      text: "Please rotate production token SECRET_SAMPLE_TOKEN_42",
      provider: "claudeCode",
      sessionId: "sess-alpha-77",
      clientId: "outbox-001",
      allowForegroundFallback: true,
    },
    createdAt: 1734200000000,
    state: "queued",
  },
];

test("outbox entries are encrypted with AES-256-GCM and never contain plaintext on disk", async () => {
  const mem = makeMemoryBackend();
  const store = createOutboxStore(mem.backend);

  await store.write(SAMPLE_ENTRIES);

  const raw = mem.getEncrypted();
  assert.equal(typeof raw, "string");
  assert.equal(raw.includes("SECRET_SAMPLE_TOKEN_42"), false);
  assert.equal(raw.includes("Please rotate"), false);
  assert.equal(raw.includes("desk-secret-99"), false);
  assert.equal(raw.includes("sess-alpha-77"), false);

  const envelope = JSON.parse(raw);
  assert.equal(envelope.v, 1);
  assert.equal(envelope.alg, "aes-256-gcm");
  assert.equal(typeof envelope.iv, "string");
  assert.equal(typeof envelope.ct, "string");

  const key = mem.keys.get(OUTBOX_KEY_NAME);
  assert.equal(typeof key, "string");
  const opened = await openCachePayload(key, OUTBOX_AAD, raw);
  assert.deepEqual(opened, SAMPLE_ENTRIES);

  const reopened = createOutboxStore(mem.backend);
  assert.deepEqual(await reopened.read(), SAMPLE_ENTRIES);

  await store.write([]);
  assert.equal(mem.getEncrypted(), null);
});

test("legacy plaintext outbox file is migrated once into encrypted storage and deleted", async () => {
  const legacyJson = JSON.stringify(SAMPLE_ENTRIES);
  const mem = makeMemoryBackend({ legacy: legacyJson });
  const store = createOutboxStore(mem.backend);

  const migrated = await store.read();
  assert.deepEqual(migrated, SAMPLE_ENTRIES);
  assert.equal(mem.getLegacy(), null, "legacy plaintext file must be deleted after migration");

  const raw = mem.getEncrypted();
  assert.equal(typeof raw, "string");
  assert.equal(raw.includes("SECRET_SAMPLE_TOKEN_42"), false);

  const secondStore = createOutboxStore(mem.backend);
  assert.deepEqual(await secondStore.read(), SAMPLE_ENTRIES);
});

test("corrupt or empty legacy plaintext file is removed without crashing", async () => {
  const mem = makeMemoryBackend({ legacy: "{not-json" });
  const store = createOutboxStore(mem.backend);
  assert.deepEqual(await store.read(), []);
  assert.equal(mem.getLegacy(), null);
});

test("concurrent writes serialize in order and await async disk completion", async () => {
  const mem = makeMemoryBackend({ writeDelayMs: 20 });
  const store = createOutboxStore(mem.backend);

  const first = [{ ...SAMPLE_ENTRIES[0], params: { ...SAMPLE_ENTRIES[0].params, text: "first message" } }];
  const second = [{ ...SAMPLE_ENTRIES[0], params: { ...SAMPLE_ENTRIES[0].params, text: "second message" } }];
  const third = [{ ...SAMPLE_ENTRIES[0], params: { ...SAMPLE_ENTRIES[0].params, text: "final message" } }];

  const p1 = store.write(first);
  const p2 = store.write(second);
  const p3 = store.write(third);
  await Promise.all([p1, p2, p3]);

  assert.equal(mem.getMaxConcurrentWrites(), 1, "writes must never overlap");
  assert.deepEqual(
    mem.writeLog.map((item) => item.event),
    ["start", "end", "start", "end", "start", "end"],
  );
  const restored = await store.read();
  assert.equal(restored.length, 1);
  assert.equal(restored[0].params.text, "final message");
});

test("tampered ciphertext or wrong key returns empty list safely", async () => {
  const mem = makeMemoryBackend();
  const store = createOutboxStore(mem.backend);
  await store.write(SAMPLE_ENTRIES);

  const env = JSON.parse(mem.getEncrypted());
  mem.setEncrypted(JSON.stringify({ ...env, ct: `${env.ct.slice(0, -2)}AA` }));
  assert.deepEqual(await store.read(), []);

  await store.write(SAMPLE_ENTRIES);
  mem.keys.delete(OUTBOX_KEY_NAME);
  assert.deepEqual(await store.read(), []);
});

test("Outbox.submit awaits encrypted persistence so lock-queued prompts are durably saved before resolving", async () => {
  const mem = makeMemoryBackend({ writeDelayMs: 25 });
  const store = createOutboxStore(mem.backend);
  const outbox = new Outbox({
    sender: () => async () => ({ accepted: true }),
    save: (entries) => store.write(entries),
    newId: () => "lock-entry-1",
    locked: () => true,
  });

  await outbox.submit(
    { desktopId: "desk-lock", provider: "claudeCode", sessionId: "s-lock" },
    { text: "TOP_SECRET_LOCKED_PROMPT", allowForegroundFallback: true },
  );

  const raw = mem.getEncrypted();
  assert.equal(typeof raw, "string", "encrypted outbox must already be flushed when submit resolves");
  assert.equal(raw.includes("TOP_SECRET_LOCKED_PROMPT"), false);

  const restored = new Outbox({
    sender: () => null,
    save: (entries) => store.write(entries),
    newId: () => "unused",
  });
  restored.restore(await store.read());
  assert.deepEqual(
    restored.entries().map((item) => [item.params.text, item.state, item.params.allowForegroundFallback]),
    [["TOP_SECRET_LOCKED_PROMPT", "held", true]],
  );
});

test("Q-31: selectOrphanOutboxFileUris keeps queued and in-session staged files and refuses paths outside stage root", () => {
  const stageRoot = "file:///var/mobile/Caches/fuyu-outbox-v1/files";
  const entries = [
    {
      ...SAMPLE_ENTRIES[0],
      attachments: [
        {
          id: "att-keep",
          uri: `${stageRoot}/att-kept.jpg`,
          name: "kept.jpg",
          bytes: 1200,
          mime: "image/jpeg",
          kind: "image",
        },
      ],
    },
  ];
  const existing = [
    `${stageRoot}/att-kept.jpg`,
    `${stageRoot}/att-orphan-1.png`,
    `${stageRoot}/att-staging-now.pdf`,
    `${stageRoot}-sibling/att-other.png`,
    `${stageRoot}/../fuyu-outbox.enc`,
    "file:///var/mobile/Documents/important.txt",
    `${stageRoot}/att-orphan-2.txt`,
  ];
  const protectedUris = new Set([`${stageRoot}/att-staging-now.pdf`]);
  const orphans = selectOrphanOutboxFileUris(stageRoot, existing, entries, protectedUris);
  assert.deepEqual(orphans, [`${stageRoot}/att-orphan-1.png`, `${stageRoot}/att-orphan-2.txt`]);
});

test("Q-31: pruneOrphanStageFiles removes leftover copies even when outbox is empty and survives individual delete errors", () => {
  const stageRoot = "file:///cache/fuyu-outbox-v1/files/";
  const deleted = [];
  const count = pruneOrphanStageFiles({
    stageDirUri: stageRoot,
    listFiles: () => [
      `${stageRoot}att-locked.png`,
      `${stageRoot}att-stale.jpg`,
      "file:///cache/fuyu-outbox-v1/fuyu-outbox.enc",
    ],
    deleteFile: (uri) => {
      if (uri.endsWith("att-locked.png")) throw new Error("EPERM");
      deleted.push(uri);
    },
    entries: [],
  });
  assert.equal(count, 1);
  assert.deepEqual(deleted, [`${stageRoot}att-stale.jpg`]);
});
