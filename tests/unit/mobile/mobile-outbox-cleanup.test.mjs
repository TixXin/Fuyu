import assert from "node:assert/strict";
import { test } from "node:test";
import { Outbox } from "../../../src/mobile/src/core/outbox.ts";
import { createOutboxStore, OUTBOX_KEY_NAME } from "../../../src/mobile/src/core/outboxPersistence.ts";

function makeStoreHarness() {
  const keys = new Map();
  let encrypted = null;
  let legacy = null;
  let failKeyRead = false;
  let keyRemoves = 0;

  const backend = {
    async readEncrypted() {
      return encrypted;
    },
    async writeEncrypted(content) {
      encrypted = content;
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
      if (failKeyRead) throw new Error("errSecInteractionNotAllowed");
      return keys.get(name) ?? null;
    },
    async writeKey(name, value) {
      keys.set(name, value);
    },
    async removeKey(name) {
      keyRemoves += 1;
      keys.delete(name);
    },
  };

  return {
    backend,
    keys,
    getEncrypted: () => encrypted,
    getKeyRemoves: () => keyRemoves,
    setFailKeyRead: (value) => {
      failKeyRead = value;
    },
  };
}

function makeAttachment(id) {
  return {
    id,
    uri: `file:///cache/fuyu-outbox-v1/files/att-${id}.png`,
    name: `${id}.png`,
    bytes: 128,
    mime: "image/png",
    kind: "image",
  };
}

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

test("Q-62: emptying outbox deletes keychain key and next write generates a fresh key", async () => {
  const h = makeStoreHarness();
  const store = createOutboxStore(h.backend);
  const sample = {
    id: "q62-1",
    desktopId: "desk-1",
    provider: "claudeCode",
    sessionId: "s-1",
    params: { text: "hello", provider: "claudeCode", sessionId: "s-1", clientId: "q62-1" },
    createdAt: 1734500000000,
    state: "queued",
  };

  await store.write([sample]);
  const firstKey = h.keys.get(OUTBOX_KEY_NAME);
  assert.ok(firstKey);
  assert.ok(h.getEncrypted());

  await store.write([]);
  assert.equal(h.getEncrypted(), null);
  assert.equal(h.keys.has(OUTBOX_KEY_NAME), false, "outbox keychain key must be deleted when queue becomes empty");
  assert.equal(h.getKeyRemoves(), 1);

  await store.write([{ ...sample, id: "q62-2" }]);
  const secondKey = h.keys.get(OUTBOX_KEY_NAME);
  assert.ok(secondKey);
  assert.notEqual(secondKey, firstKey, "subsequent write after empty queue must generate a fresh key");
  assert.equal((await store.read()).length, 1);

  h.setFailKeyRead(true);
  await store.write([]);
  assert.equal(h.keys.get(OUTBOX_KEY_NAME), secondKey, "keychain read error must still preserve key on empty write");
  assert.ok(h.getEncrypted());
});

test("Q-62: dropDesktop removes sending entries on unpair, runs cleanup, deletes outbox key when empty, and ignores late settlements", async () => {
  for (const settleKind of ["accepted", "rejected-answer", "transient-error", "fatal-error"]) {
    const h = makeStoreHarness();
    const store = createOutboxStore(h.backend);
    const inflight = deferred();
    const started = deferred();
    const cleaned = [];
    let next = 0;

    const outbox = new Outbox({
      sender: (desktopId) =>
        desktopId === "desk-A"
          ? async () => {
              started.resolve();
              return inflight.promise;
            }
          : null,
      save: (entries) => store.write(entries),
      cleanup: (entries) => cleaned.push(...entries.map((item) => item.id)),
      newId: () => `e-${++next}`,
    });

    const pendingSubmit = outbox.submit(
      { desktopId: "desk-A", provider: "claudeCode", sessionId: "s-1" },
      { text: "in-flight prompt" },
      [makeAttachment("att-1")],
    );
    await started.promise;
    assert.deepEqual(
      outbox.entries().map((item) => [item.id, item.state]),
      [["e-1", "sending"]],
    );

    const queuedSubmit = outbox.submit(
      { desktopId: "desk-A", provider: "claudeCode", sessionId: "s-1" },
      { text: "queued behind sending" },
      [makeAttachment("att-2")],
    );
    await outbox.waitSaved();
    assert.equal(outbox.entries().length, 2);

    outbox.dropDesktop("desk-A");
    assert.deepEqual(outbox.entries(), [], `dropDesktop must remove sending entries too (${settleKind})`);
    assert.deepEqual(cleaned.sort(), ["e-1", "e-2"]);

    await outbox.waitSaved();
    assert.equal(h.getEncrypted(), null);
    assert.equal(h.keys.has(OUTBOX_KEY_NAME), false, `outbox key must be deleted after unpair empties queue (${settleKind})`);

    if (settleKind === "accepted") inflight.resolve({ accepted: true });
    else if (settleKind === "rejected-answer") inflight.resolve({ accepted: false, errorCode: "FAILED" });
    else if (settleKind === "transient-error") inflight.reject(Object.assign(new Error("gone"), { code: "DISCONNECTED" }));
    else inflight.reject(Object.assign(new Error("boom"), { code: "BAD_REQUEST" }));

    await Promise.all([pendingSubmit, queuedSubmit]);
    await outbox.waitSaved();
    assert.deepEqual(outbox.entries(), [], `late ${settleKind} settlement must not resurrect dropped entry`);
    assert.deepEqual(cleaned.sort(), ["e-1", "e-2"], `late ${settleKind} settlement must not trigger duplicate cleanup`);
    assert.equal(h.keys.has(OUTBOX_KEY_NAME), false);
    assert.equal(h.getEncrypted(), null);
  }
});

test("Q-62: dropDesktop keeps other desktops intact and deletes outbox key only after the last desktop is cleared", async () => {
  const h = makeStoreHarness();
  const store = createOutboxStore(h.backend);
  const inflight = deferred();
  const started = deferred();
  let next = 0;

  const outbox = new Outbox({
    sender: (desktopId) =>
      desktopId === "desk-A"
        ? async () => {
            started.resolve();
            return inflight.promise;
          }
        : null,
    save: (entries) => store.write(entries),
    newId: () => `m-${++next}`,
  });

  const pA = outbox.submit({ desktopId: "desk-A", provider: "claudeCode", sessionId: "s-1" }, { text: "A sending" });
  await started.promise;
  const pB = outbox.submit({ desktopId: "desk-B", provider: "codex", sessionId: "s-2" }, { text: "B queued" });
  await outbox.waitSaved();

  outbox.dropDesktop("desk-A");
  await outbox.waitSaved();
  assert.deepEqual(outbox.entries().map((item) => item.desktopId), ["desk-B"]);
  assert.equal(h.keys.has(OUTBOX_KEY_NAME), true, "key must remain while another desktop still has queued entries");
  assert.ok(h.getEncrypted());

  inflight.resolve({ accepted: true });
  await Promise.all([pA, pB]);

  outbox.dropDesktop("desk-B");
  await outbox.waitSaved();
  assert.deepEqual(outbox.entries(), []);
  assert.equal(h.getEncrypted(), null);
  assert.equal(h.keys.has(OUTBOX_KEY_NAME), false, "key must be removed once the last entry is cleared");
});
