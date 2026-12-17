import assert from "node:assert/strict";
import { test } from "node:test";
import { generateCacheKey, openCachePayload, sealCachePayload } from "../../../src/mobile/src/core/localCacheCrypto.ts";
import { Outbox } from "../../../src/mobile/src/core/outbox.ts";
import {
  migrateOutboxLocation,
  rewriteAttachmentUris,
  shouldUsePersistentOutboxDir,
} from "../../../src/mobile/src/core/outboxMigration.ts";
import { OUTBOX_AAD, OUTBOX_KEY_NAME } from "../../../src/mobile/src/core/outboxPersistence.ts";

const OLD_FILES_URI = "file:///data/cache/fuyu-outbox-v1/files/";
const NEW_FILES_URI = "file:///data/files/fuyu-outbox-v1/files/";

function makeEntry(id, attachmentNames = []) {
  return {
    id,
    desktopId: "desk-mig-1",
    provider: "claudeCode",
    sessionId: "sess-mig-1",
    params: {
      text: `Prompt ${id}`,
      provider: "claudeCode",
      sessionId: "sess-mig-1",
      clientId: id,
      allowForegroundFallback: false,
    },
    ...(attachmentNames.length
      ? {
          attachments: attachmentNames.map((name, idx) => ({
            id: `att-${id}-${idx}`,
            uri: `${OLD_FILES_URI}${name}`,
            name: `orig-${idx}.png`,
            bytes: 16,
            mime: "image/png",
            kind: "image",
          })),
        }
      : {}),
    createdAt: 1734400000000,
    state: "queued",
  };
}

function makeMigrationHarness() {
  let oldRootExists = false;
  let oldEncrypted = null;
  let newEncrypted = null;
  const oldFiles = new Map();
  const newFiles = new Map();
  const keys = new Map();
  const faults = {
    failCopyOnName: null,
    failDeleteOldEncrypted: false,
    failDeleteOldFileOnName: null,
    failReadKey: false,
  };
  let keyWrites = 0;
  let newEncryptedWrites = 0;
  const copyCalls = [];

  const backend = {
    oldFilesDirUri: OLD_FILES_URI,
    newFilesDirUri: NEW_FILES_URI,
    async hasOldLocation() {
      return oldRootExists || oldEncrypted !== null || oldFiles.size > 0;
    },
    async readOldEncrypted() {
      return oldEncrypted;
    },
    async readNewEncrypted() {
      return newEncrypted;
    },
    async writeNewEncrypted(content) {
      newEncryptedWrites += 1;
      newEncrypted = content;
    },
    async listOldAttachmentFiles() {
      return [...oldFiles.keys()].sort();
    },
    async hasNewAttachmentFile(name) {
      return newFiles.has(name);
    },
    async copyOldAttachmentToNew(name) {
      copyCalls.push(name);
      if (faults.failCopyOnName === name) throw new Error("CRASH_MID_COPY");
      const data = oldFiles.get(name);
      if (data === undefined) throw new Error("MISSING_OLD_FILE");
      newFiles.set(name, new Uint8Array(data));
    },
    async deleteOldEncrypted() {
      if (faults.failDeleteOldEncrypted) throw new Error("CRASH_BEFORE_DELETE_OLD_ENC");
      oldEncrypted = null;
    },
    async deleteOldAttachmentFile(name) {
      if (faults.failDeleteOldFileOnName === name) throw new Error("CRASH_MID_DELETE_OLD_FILES");
      oldFiles.delete(name);
    },
    async deleteOldRootIfEmpty() {
      if (oldEncrypted === null && oldFiles.size === 0) oldRootExists = false;
    },
    async readKey(name) {
      if (faults.failReadKey) throw new Error("errSecInteractionNotAllowed");
      return keys.get(name) ?? null;
    },
    async writeKey(name, value) {
      keyWrites += 1;
      keys.set(name, value);
    },
  };

  return {
    backend,
    oldFiles,
    newFiles,
    keys,
    faults,
    copyCalls,
    seedOld: async (entries, filesObj) => {
      oldRootExists = true;
      const key = keys.get(OUTBOX_KEY_NAME) ?? generateCacheKey();
      keys.set(OUTBOX_KEY_NAME, key);
      oldEncrypted = await sealCachePayload(key, OUTBOX_AAD, entries);
      for (const [name, content] of Object.entries(filesObj)) {
        oldFiles.set(name, new TextEncoder().encode(content));
      }
      return key;
    },
    getOldEncrypted: () => oldEncrypted,
    getNewEncrypted: () => newEncrypted,
    hasOldRoot: () => oldRootExists,
    getKeyWrites: () => keyWrites,
    getNewEncryptedWrites: () => newEncryptedWrites,
  };
}

test("Q-58: shouldUsePersistentOutboxDir enables document storage on android and keeps ios in cache until excludeFromBackup exists", () => {
  assert.equal(shouldUsePersistentOutboxDir("android"), true);
  assert.equal(shouldUsePersistentOutboxDir("ios"), false);
  assert.equal(shouldUsePersistentOutboxDir("ios", false), false);
  assert.equal(shouldUsePersistentOutboxDir("ios", true), true);
  assert.equal(shouldUsePersistentOutboxDir("web"), false);
});

test("Q-58: rewriteAttachmentUris only rewrites direct children of old stage directory", () => {
  const entry = makeEntry("e-1", ["att-a.png"]);
  entry.attachments.push({
    id: "att-outside",
    uri: "file:///other/place/att-b.png",
    name: "b.png",
    bytes: 10,
    mime: "image/png",
    kind: "image",
  });
  const rewritten = rewriteAttachmentUris([entry], OLD_FILES_URI, NEW_FILES_URI);
  assert.equal(rewritten[0].attachments[0].uri, `${NEW_FILES_URI}att-a.png`);
  assert.equal(rewritten[0].attachments[1].uri, "file:///other/place/att-b.png");
  assert.equal(entry.attachments[0].uri, `${OLD_FILES_URI}att-a.png`);
});

test("Q-58: one-time migration moves encrypted outbox and attachments, deletes old location, and second startup is a no-op", async () => {
  const h = makeMigrationHarness();
  const key = await h.seedOld([makeEntry("m-1", ["att-1.png", "att-2.pdf"])], {
    "att-1.png": "PNG-BYTES-1",
    "att-2.pdf": "PDF-BYTES-2",
  });

  const first = await migrateOutboxLocation(h.backend);
  assert.equal(first.status, "migrated");
  assert.equal(h.getOldEncrypted(), null);
  assert.equal(h.oldFiles.size, 0);
  assert.equal(h.hasOldRoot(), false);
  assert.equal(new TextDecoder().decode(h.newFiles.get("att-1.png")), "PNG-BYTES-1");
  assert.equal(new TextDecoder().decode(h.newFiles.get("att-2.pdf")), "PDF-BYTES-2");

  const opened = await openCachePayload(key, OUTBOX_AAD, h.getNewEncrypted());
  assert.equal(opened.length, 1);
  assert.deepEqual(
    opened[0].attachments.map((att) => att.uri),
    [`${NEW_FILES_URI}att-1.png`, `${NEW_FILES_URI}att-2.pdf`],
  );

  const writesBefore = h.getNewEncryptedWrites();
  const second = await migrateOutboxLocation(h.backend);
  assert.equal(second.status, "noop");
  assert.equal(h.getNewEncryptedWrites(), writesBefore);
});

test("Q-58: crash midway through attachment copy resumes cleanly on restart without losing data", async () => {
  const h = makeMigrationHarness();
  const key = await h.seedOld([makeEntry("m-copy", ["att-a.png", "att-b.png"])], {
    "att-a.png": "FIRST-FILE",
    "att-b.png": "SECOND-FILE",
  });

  h.faults.failCopyOnName = "att-b.png";
  await assert.rejects(() => migrateOutboxLocation(h.backend), /CRASH_MID_COPY/);
  assert.notEqual(h.getOldEncrypted(), null, "old encrypted outbox must stay intact after copy crash");
  assert.equal(h.oldFiles.size, 2, "old attachments must stay intact after copy crash");
  assert.equal(h.newFiles.has("att-a.png"), true);
  assert.equal(h.newFiles.has("att-b.png"), false);

  h.faults.failCopyOnName = null;
  h.copyCalls.length = 0;
  const resumed = await migrateOutboxLocation(h.backend);
  assert.equal(resumed.status, "migrated");
  assert.deepEqual(h.copyCalls, ["att-b.png"], "already-copied attachment must not be re-copied");
  assert.equal(h.oldFiles.size, 0);
  assert.equal(h.getOldEncrypted(), null);
  const opened = await openCachePayload(key, OUTBOX_AAD, h.getNewEncrypted());
  assert.equal(opened.length, 1);
  assert.equal(opened[0].attachments[1].uri, `${NEW_FILES_URI}att-b.png`);
});

test("Q-58: crash after writing new encrypted outbox but before deleting old location never duplicates entries or double-sends", async () => {
  const h = makeMigrationHarness();
  const key = await h.seedOld([makeEntry("m-dup", ["att-only.png"])], {
    "att-only.png": "ONLY-ATTACHMENT",
  });

  h.faults.failDeleteOldEncrypted = true;
  await assert.rejects(() => migrateOutboxLocation(h.backend), /CRASH_BEFORE_DELETE_OLD_ENC/);
  assert.notEqual(h.getNewEncrypted(), null);
  assert.notEqual(h.getOldEncrypted(), null);

  h.faults.failDeleteOldEncrypted = false;
  const resumed = await migrateOutboxLocation(h.backend);
  assert.equal(resumed.status, "migrated");
  assert.equal(h.getOldEncrypted(), null);
  assert.equal(h.oldFiles.size, 0);

  const opened = await openCachePayload(key, OUTBOX_AAD, h.getNewEncrypted());
  assert.equal(opened.length, 1, "entries must be deduplicated by id across crash recovery");
  assert.equal(opened[0].id, "m-dup");

  const sent = [];
  const outbox = new Outbox({
    sender: () => async (params) => {
      sent.push(params.clientId);
      return { accepted: true };
    },
    save: () => undefined,
    newId: () => "unused",
  });
  outbox.restore(opened);
  await outbox.flush();
  assert.deepEqual(sent, [], "restored entries stay held until user confirms");
  assert.equal(outbox.entries().length, 1);
  await outbox.confirm("m-dup");
  assert.deepEqual(sent, ["m-dup"], "confirming sends the entry exactly once");
});

test("Q-58: crash after deleting old encrypted outbox cleans leftover old attachments without resurrecting deleted ones", async () => {
  const h = makeMigrationHarness();
  const key = await h.seedOld([makeEntry("m-clean", ["att-1.png", "att-2.png"])], {
    "att-1.png": "ONE",
    "att-2.png": "TWO",
  });

  h.faults.failDeleteOldFileOnName = "att-2.png";
  await assert.rejects(() => migrateOutboxLocation(h.backend), /CRASH_MID_DELETE_OLD_FILES/);
  assert.equal(h.getOldEncrypted(), null);
  assert.equal(h.oldFiles.has("att-2.png"), true);

  h.newFiles.delete("att-2.png");
  const newEncBefore = h.getNewEncrypted();

  h.faults.failDeleteOldFileOnName = null;
  const resumed = await migrateOutboxLocation(h.backend);
  assert.equal(resumed.status, "cleaned");
  assert.equal(h.oldFiles.size, 0);
  assert.equal(h.hasOldRoot(), false);
  assert.equal(h.newFiles.has("att-2.png"), false, "leftover old attachment must not be resurrected after old encrypted file is gone");
  assert.equal(h.getNewEncrypted(), newEncBefore);
  const opened = await openCachePayload(key, OUTBOX_AAD, h.getNewEncrypted());
  assert.equal(opened.length, 1);
});

test("Q-58: keychain read error during migration aborts without deleting old data or rotating key", async () => {
  const h = makeMigrationHarness();
  const key = await h.seedOld([makeEntry("m-kc", ["att-kc.png"])], {
    "att-kc.png": "KC-BYTES",
  });
  const oldEncBefore = h.getOldEncrypted();
  h.faults.failReadKey = true;

  const aborted = await migrateOutboxLocation(h.backend);
  assert.equal(aborted.status, "aborted-keychain-error");
  assert.equal(h.getKeyWrites(), 0);
  assert.equal(h.getOldEncrypted(), oldEncBefore);
  assert.equal(h.oldFiles.has("att-kc.png"), true);
  assert.equal(h.getNewEncrypted(), null);

  h.faults.failReadKey = false;
  const finished = await migrateOutboxLocation(h.backend);
  assert.equal(finished.status, "migrated");
  assert.equal(h.getOldEncrypted(), null);
  const opened = await openCachePayload(key, OUTBOX_AAD, h.getNewEncrypted());
  assert.equal(opened[0].id, "m-kc");
});
