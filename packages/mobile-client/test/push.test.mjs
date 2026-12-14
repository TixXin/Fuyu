import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { createIdentity, derivePushKey, fromBase64Url, judgePush, loadIdentity, openPush, PUSH_MAX_AGE_MS, PUSH_MAX_SKEW_MS, PUSH_SEEN_LIMIT, rememberPush, sealPush, toBase64Url } from "../src/index.mjs";

const vector = JSON.parse(readFileSync(new URL("./push-vector.json", import.meta.url), "utf8"));

async function vectorKey(own, peer) {
  const identity = await loadIdentity(own);
  return derivePushKey(identity.keys.privateKey, peer.publicKey);
}

test("both sides derive the vector key from their own identity", async () => {
  assert.equal(toBase64Url(await vectorKey(vector.desktop, vector.phone)), vector.key);
  assert.equal(toBase64Url(await vectorKey(vector.phone, vector.desktop)), vector.key);
});

test("the vector envelope is reproduced and opens", async () => {
  const key = fromBase64Url(vector.key);
  const nonce = fromBase64Url(vector.envelope.n);
  const envelope = await sealPush({ key, desktopId: vector.desktop.id, deviceId: vector.phone.id, payload: vector.payload, nonce });
  assert.deepEqual(envelope, vector.envelope);
  assert.deepEqual(await openPush({ key, deviceId: vector.phone.id, envelope }), vector.payload);
});

test("another phone, another desktop id, a changed byte or another key cannot open it", async () => {
  const key = fromBase64Url(vector.key);
  const open = (envelope, deviceId = vector.phone.id, use = key) => openPush({ key: use, deviceId, envelope });
  const flipped = fromBase64Url(vector.envelope.c);
  flipped[0] ^= 1;
  await assert.rejects(open(vector.envelope, "m-someone-else-01"), { code: "DECRYPT" });
  await assert.rejects(open({ ...vector.envelope, d: "desk-someone-else" }), { code: "DECRYPT" });
  await assert.rejects(open({ ...vector.envelope, c: toBase64Url(flipped) }), { code: "DECRYPT" });
  const stranger = await createIdentity();
  await assert.rejects(open(vector.envelope, vector.phone.id, await derivePushKey(stranger.keys.privateKey, vector.desktop.publicKey)), { code: "DECRYPT" });
  await assert.rejects(open({ ...vector.envelope, v: 2 }), { code: "VERSION" });
});

test("sealing refuses fields that do not fit", async () => {
  const key = fromBase64Url(vector.key);
  const seal = (payload) => sealPush({ key, desktopId: vector.desktop.id, deviceId: vector.phone.id, payload: { ...vector.payload, ...payload } });
  await assert.rejects(seal({ id: "short" }), { code: "BAD_PAYLOAD" });
  await assert.rejects(seal({ title: "" }), { code: "BAD_PAYLOAD" });
  await assert.rejects(seal({ body: "长".repeat(241) }), { code: "BAD_PAYLOAD" });
  await assert.rejects(seal({ open: { screen: "session", sessionId: "s".repeat(3000) } }), { code: "TOO_LARGE" });
  await seal({ body: "长".repeat(240) });
});

test("old, future and repeated pushes are told apart from fresh ones", () => {
  const { ts, id } = vector.payload;
  assert.equal(judgePush(vector.payload, { now: ts }), "fresh");
  assert.equal(judgePush(vector.payload, { now: ts + PUSH_MAX_AGE_MS + 1 }), "stale");
  assert.equal(judgePush(vector.payload, { now: ts - PUSH_MAX_SKEW_MS - 1 }), "stale");
  assert.equal(judgePush(vector.payload, { now: ts, seen: [{ id, at: ts }] }), "replay");
  assert.equal(judgePush(vector.payload, { now: ts, seen: [id] }), "replay");
  assert.equal(judgePush(vector.payload, { now: ts + 60_000, seen: [{ id, at: ts - PUSH_MAX_AGE_MS - 1 }] }), "fresh");
});

test("seen ids are kept for the whole window, capped at 512 and dropped by age", () => {
  assert.equal(PUSH_SEEN_LIMIT, 512);
  const start = 1_000_000;
  let seen = [];
  for (let index = 0; index < 200; index += 1) seen = rememberPush(seen, `notice-${index}`, start + index);
  assert.equal(seen.length, 200);
  assert.equal(seen[0].id, "notice-0");
  for (let index = 200; index < PUSH_SEEN_LIMIT + 5; index += 1) seen = rememberPush(seen, `notice-${index}`, start + index);
  assert.equal(seen.length, PUSH_SEEN_LIMIT);
  assert.equal(seen[0].id, "notice-5");
  assert.deepEqual(rememberPush([{ id: "a", at: start }, { id: "b", at: start + 1 }], "a", start + 2), [{ id: "b", at: start + 1 }, { id: "a", at: start + 2 }]);
  const later = start + PUSH_MAX_AGE_MS + 1000;
  assert.deepEqual(rememberPush(seen, "fresh-one", later).map((entry) => entry.id), ["fresh-one"]);
  assert.deepEqual(rememberPush(["old"], "new", start), [{ id: "old", at: start }, { id: "new", at: start }]);
});
