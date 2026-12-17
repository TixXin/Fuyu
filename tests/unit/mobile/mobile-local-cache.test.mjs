import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { DEMO_DESKTOP_ID } from "../../../src/mobile/src/core/demo/types.ts";
import {
  CACHE_KEY_PREFIX,
  desktopDirName,
  desktopKeyName,
  transcriptFileName,
} from "../../../src/mobile/src/core/localCacheCrypto.ts";
import { createLocalCache } from "../../../src/mobile/src/core/localCacheEngine.ts";
import {
  createFsBackend,
  createMemoryKeys,
  makeMessage,
  makeSession,
  walkTree,
} from "./localCacheFixture.mjs";

test("cache writes AES-256-GCM ciphertext to disk with zero plaintext leakage and fresh IVs", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cache-enc-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = createFsBackend(root);
  const keys = createMemoryKeys();
  let clock = 1_700_000_100_000;
  const cache = createLocalCache({ files, keys, isDemo: () => false, now: () => clock });

  const desktopId = "desktop-alpha-secret-id";
  const secretTitle = "SECRET_TITLE_XYZ_987";
  const secretMessage = "SECRET_MESSAGE_TOKEN_sk-live-1234567890";
  const secretClip = "SECRET_CLIPBOARD_PASS_42_hunter2";
  const secretCwd = "/Users/alice/top-secret-payroll";

  await cache.saveSessions(desktopId, [makeSession("sess-secret-1", secretTitle, { cwd: secretCwd })]);
  await cache.saveTranscript(desktopId, "claudeCode", "sess-secret-1", [makeMessage(1, secretMessage)], false);
  await cache.saveClipboard(
    desktopId,
    [{ id: "clip-1", text: secretClip, truncated: false, copiedAt: clock, favorite: true, kind: "text" }],
    2,
  );

  const tree = walkTree(root);
  const fileEntries = tree.filter((entry) => !entry.isDir);
  assert.ok(fileEntries.length >= 4);

  const sensitiveSamples = [desktopId, "sess-secret-1", secretTitle, secretMessage, secretClip, secretCwd, "claudeCode"];
  for (const entry of tree) {
    for (const sample of sensitiveSamples) {
      assert.equal(entry.name.includes(sample), false, `filename leaked ${sample}: ${entry.name}`);
    }
    if (!entry.isDir) {
      const raw = readFileSync(entry.full, "utf8");
      for (const sample of sensitiveSamples) {
        assert.equal(raw.includes(sample), false, `file content leaked ${sample} in ${entry.name}`);
      }
      const parsed = JSON.parse(raw);
      assert.equal(parsed.v, 1);
      assert.equal(parsed.alg, "aes-256-gcm");
      assert.equal(typeof parsed.iv, "string");
      assert.equal(typeof parsed.ct, "string");
    }
  }

  const dirName = await desktopDirName(desktopId);
  const firstSessionsRaw = readFileSync(join(root, dirName, "sessions.enc"), "utf8");
  clock += 5000;
  await cache.saveSessions(desktopId, [makeSession("sess-secret-1", secretTitle, { cwd: secretCwd })]);
  const secondSessionsRaw = readFileSync(join(root, dirName, "sessions.enc"), "utf8");
  assert.notEqual(JSON.parse(firstSessionsRaw).iv, JSON.parse(secondSessionsRaw).iv);
  assert.notEqual(JSON.parse(firstSessionsRaw).ct, JSON.parse(secondSessionsRaw).ct);

  const loadedSessions = await cache.readSessions(desktopId);
  assert.equal(loadedSessions?.sessions.length, 1);
  assert.equal(loadedSessions?.sessions[0].title, secretTitle);
  assert.equal(loadedSessions?.syncedAt, clock);

  const loadedTranscript = await cache.readTranscript(desktopId, "claudeCode", "sess-secret-1");
  assert.equal(loadedTranscript?.messages.length, 1);
  assert.equal(loadedTranscript?.messages[0].blocks[0].text, secretMessage);

  const loadedClipboard = await cache.readClipboard(desktopId);
  assert.equal(loadedClipboard?.items.length, 1);
  assert.equal(loadedClipboard?.items[0].text, secretClip);
  assert.equal(loadedClipboard?.hidden, 2);

  assert.equal(keys.map.size, 1);
  const expectedKeyName = await desktopKeyName(desktopId);
  assert.ok(expectedKeyName.startsWith(CACHE_KEY_PREFIX));
  assert.match(expectedKeyName, /^[a-zA-Z0-9._-]+$/);
  assert.ok(keys.map.has(expectedKeyName));
});

test("tampering, cross-desktop transplant, and cross-session transplant fail authentication cleanly", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cache-tamper-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = createFsBackend(root);
  const keys = createMemoryKeys();
  const cache = createLocalCache({ files, keys, isDemo: () => false, now: () => 1_700_000_200_000 });

  await cache.saveSessions("desk-A", [makeSession("s1", "Alpha session")]);
  await cache.saveSessions("desk-B", [makeSession("s2", "Beta session")]);
  await cache.saveTranscript("desk-A", "claudeCode", "s1", [makeMessage(1, "Alpha msg 1")], false);
  await cache.saveTranscript("desk-A", "claudeCode", "s2", [makeMessage(1, "Alpha msg 2")], false);

  const dirA = await desktopDirName("desk-A");
  const dirB = await desktopDirName("desk-B");
  const fileS1 = await transcriptFileName("claudeCode", "s1");
  const fileS2 = await transcriptFileName("claudeCode", "s2");

  const sessionsA = readFileSync(join(root, dirA, "sessions.enc"), "utf8");
  writeFileSync(join(root, dirB, "sessions.enc"), sessionsA, "utf8");
  assert.equal(await cache.readSessions("desk-B"), null);

  const transcriptS1 = readFileSync(join(root, dirA, fileS1), "utf8");
  writeFileSync(join(root, dirA, fileS2), transcriptS1, "utf8");
  assert.equal(await cache.readTranscript("desk-A", "claudeCode", "s2"), null);

  const parsed = JSON.parse(sessionsA);
  const ctBytes = Buffer.from(parsed.ct, "base64url");
  ctBytes[0] ^= 0xff;
  writeFileSync(join(root, dirA, "sessions.enc"), JSON.stringify({ ...parsed, ct: ctBytes.toString("base64url") }), "utf8");
  assert.equal(await cache.readSessions("desk-A"), null);

  const ivBytes = Buffer.from(parsed.iv, "base64url");
  ivBytes[0] ^= 0xff;
  writeFileSync(join(root, dirA, "sessions.enc"), JSON.stringify({ ...parsed, iv: ivBytes.toString("base64url") }), "utf8");
  assert.equal(await cache.readSessions("desk-A"), null);
});

test("untrusted desktop, provider, and session ids cannot escape cache root", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cache-path-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = createFsBackend(root);
  const keys = createMemoryKeys();
  const cache = createLocalCache({ files, keys, isDemo: () => false, now: () => 1_700_000_300_000 });

  const evilDesktop = "../../../etc/passwd";
  const evilProvider = "../evil:provider";
  const evilSession = "a/b\\c\0d/../../secret";

  await cache.saveTranscript(evilDesktop, evilProvider, evilSession, [makeMessage(1, "safe payload")], false);
  const loaded = await cache.readTranscript(evilDesktop, evilProvider, evilSession);
  assert.equal(loaded?.messages[0].blocks[0].text, "safe payload");
  assert.match(await desktopKeyName(evilDesktop), /^[a-zA-Z0-9._-]+$/);
});

test("unpair clears only that desktop's files and keychain key; clearAll wipes everything including orphans", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cache-clear-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = createFsBackend(root);
  const keys = createMemoryKeys();
  const cache = createLocalCache({ files, keys, isDemo: () => false, now: () => 1_700_000_500_000 });

  let clearedEvents = 0;
  cache.onCleared(() => {
    clearedEvents += 1;
  });

  await cache.saveSessions("desk-A", [makeSession("s1", "Desk A")]);
  await cache.saveTranscript("desk-A", "claudeCode", "s1", [makeMessage(1, "A secret")], false);
  await cache.saveSessions("desk-B", [makeSession("s2", "Desk B")]);
  await cache.saveClipboard("desk-B", [{ id: "c1", text: "B clip", truncated: false, copiedAt: 1, favorite: false, kind: "text" }], 0);

  const dirA = await desktopDirName("desk-A");
  const keyA = await desktopKeyName("desk-A");
  const keyB = await desktopKeyName("desk-B");

  await cache.clearDesktop("desk-A");
  assert.equal(existsSync(join(root, dirA)), false);
  assert.equal(keys.map.has(keyA), false);
  assert.equal(keys.map.has(keyB), true);
  assert.equal(await cache.readSessions("desk-A"), null);
  assert.equal((await cache.readSessions("desk-B"))?.sessions[0].title, "Desk B");

  const orphanDir = "d-0123456789abcdef0123456789abcdef";
  mkdirSync(join(root, orphanDir), { recursive: true });
  writeFileSync(join(root, orphanDir, "sessions.enc"), "stale", "utf8");
  keys.map.set(`${CACHE_KEY_PREFIX}0123456789abcdef0123456789abcdef`, "orphan-key");

  await cache.clearAll();
  assert.equal(existsSync(root), false);
  assert.equal(keys.map.size, 0);
  assert.equal(clearedEvents, 1);
  assert.deepEqual(await cache.stats(), { bytes: 0, desktops: 0, transcripts: 0 });
});

test("demo mode never reads, writes, or clears real cache or keychain", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cache-demo-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = createFsBackend(root);
  const keys = createMemoryKeys();
  let demo = false;
  const cache = createLocalCache({ files, keys, isDemo: () => demo, now: () => 1_700_000_600_000 });

  await cache.saveSessions("desk-real", [makeSession("s1", "Real session")]);
  await cache.saveTranscript("desk-real", "claudeCode", "s1", [makeMessage(1, "Real msg")], false);
  await cache.saveClipboard("desk-real", [{ id: "c1", text: "Real clip", truncated: false, copiedAt: 1, favorite: false, kind: "text" }], 0);

  demo = true;
  files.resetCounts();
  keys.resetCounts();

  assert.equal(await cache.readSessions("desk-real"), null);
  assert.equal(await cache.readSessions(DEMO_DESKTOP_ID), null);
  assert.equal(await cache.readTranscript("desk-real", "claudeCode", "s1"), null);
  assert.equal(await cache.readClipboard("desk-real"), null);
  await cache.saveSessions(DEMO_DESKTOP_ID, [makeSession("demo-1", "Demo")]);
  await cache.saveTranscript(DEMO_DESKTOP_ID, "claudeCode", "demo-1", [makeMessage(1, "Demo msg")], false);
  await cache.saveClipboard(DEMO_DESKTOP_ID, [{ id: "dc1", text: "Demo clip", truncated: false, copiedAt: 1, favorite: false, kind: "text" }], 0);
  await cache.clearDesktop("desk-real");
  await cache.clearAll();
  assert.deepEqual(await cache.stats(), { bytes: 0, desktops: 0, transcripts: 0 });

  assert.deepEqual(files.counts(), { reads: 0, writes: 0, deletes: 0 });
  assert.deepEqual(keys.counts(), { reads: 0, writes: 0, removes: 0 });

  demo = false;
  await cache.saveSessions(DEMO_DESKTOP_ID, [makeSession("demo-2", "Demo leak attempt")]);
  assert.equal((await cache.readSessions("desk-real"))?.sessions[0].title, "Real session");
  assert.equal((await cache.readTranscript("desk-real", "claudeCode", "s1"))?.messages[0].blocks[0].text, "Real msg");
  assert.equal((await cache.readClipboard("desk-real"))?.items[0].text, "Real clip");
});

test("encrypted usage snapshot persists offline per desktop, rejects tampering, and clears on unpair", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cache-usage-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = createFsBackend(root);
  const keys = createMemoryKeys();
  const clock = 1_700_000_700_000;
  const cache = createLocalCache({ files, keys, isDemo: () => false, now: () => clock });

  const usagePayload = {
    readAt: clock,
    agents: [
      { provider: "claudeCode", updatedAt: clock, fiveHour: { name: "", used: 42, resetsAt: clock + 3600_000 }, sevenDay: null },
    ],
    prefs: { warnPercent: 85, show: "remaining", codexOfficialUsage: false },
  };
  await cache.saveUsage("desk-u1", usagePayload);

  const dir = await desktopDirName("desk-u1");
  const rawCipher = readFileSync(join(root, dir, "usage.enc"), "utf8");
  assert.equal(rawCipher.includes("claudeCode"), false);
  const loaded = await cache.readUsage("desk-u1");
  assert.equal(loaded?.syncedAt, clock);
  assert.deepEqual(loaded?.payload, usagePayload);

  const parsed = JSON.parse(rawCipher);
  const ctBytes = Buffer.from(parsed.ct, "base64url");
  ctBytes[0] ^= 0xff;
  writeFileSync(join(root, dir, "usage.enc"), JSON.stringify({ ...parsed, ct: ctBytes.toString("base64url") }), "utf8");
  assert.equal(await cache.readUsage("desk-u1"), null);

  await cache.saveUsage("desk-u1", usagePayload);
  await cache.clearDesktop("desk-u1");
  assert.equal(await cache.readUsage("desk-u1"), null);
});
