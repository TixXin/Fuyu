import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import {
  createLocalCache,
  MAX_CACHED_CLIPBOARD,
  MAX_CACHED_MESSAGES,
  MAX_CACHED_TRANSCRIPTS,
} from "../../../src/mobile/src/core/localCacheEngine.ts";
import {
  formatCacheBytes,
  formatSyncTime,
  pickOldestSyncedAt,
  resolveCacheBannerTime,
} from "../../../src/mobile/src/core/localCacheFormat.ts";
import {
  createFsBackend,
  createMemoryKeys,
  makeMessage,
  totalDiskBytes,
} from "./localCacheFixture.mjs";

test("enforces 200-message tail limit, 20-transcript LRU cap, and 50 text-only clipboard cap", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cache-limits-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = createFsBackend(root);
  const keys = createMemoryKeys();
  let clock = 1_700_000_000_000;
  const cache = createLocalCache({ files, keys, isDemo: () => false, now: () => (clock += 1000) });

  assert.equal(MAX_CACHED_MESSAGES, 200);
  assert.equal(MAX_CACHED_TRANSCRIPTS, 20);
  assert.equal(MAX_CACHED_CLIPBOARD, 50);

  const manyMessages = Array.from({ length: 245 }, (_, i) => makeMessage(i + 1, `Line ${i + 1}`));
  await cache.saveTranscript("desk-1", "claudeCode", "long-sess", manyMessages, false);
  const loadedLong = await cache.readTranscript("desk-1", "claudeCode", "long-sess");
  assert.equal(loadedLong?.messages.length, 200);
  assert.equal(loadedLong?.messages[0].seq, 46);
  assert.equal(loadedLong?.messages.at(-1)?.seq, 245);
  assert.equal(loadedLong?.hasMore, true);

  for (let i = 1; i <= 20; i += 1) {
    await cache.saveTranscript("desk-2", "codex", `s-${i}`, [makeMessage(1, `body-${i}`)], false);
  }
  const touched = await cache.readTranscript("desk-2", "codex", "s-1");
  assert.equal(touched?.messages[0].blocks[0].text, "body-1");

  await cache.saveTranscript("desk-2", "codex", "s-21", [makeMessage(1, "body-21")], false);
  assert.ok(await cache.readTranscript("desk-2", "codex", "s-1"));
  assert.equal(await cache.readTranscript("desk-2", "codex", "s-2"), null);
  assert.ok(await cache.readTranscript("desk-2", "codex", "s-21"));

  const mixedClips = Array.from({ length: 65 }, (_, i) =>
    i % 4 === 0
      ? { id: `img-${i}`, text: "", truncated: false, copiedAt: 1000 + i, favorite: false, kind: "image", image: { width: 800, height: 600, bytes: 99999 } }
      : { id: `txt-${i}`, text: `Clip text ${i}`, truncated: false, copiedAt: 1000 + i, favorite: i === 1, kind: "text" },
  );
  await cache.saveClipboard("desk-1", mixedClips, 3);
  const loadedClips = await cache.readClipboard("desk-1");
  assert.ok(loadedClips);
  assert.equal(loadedClips.items.length, 48);
  assert.ok(loadedClips.items.every((item) => item.kind === "text" && !("image" in item)));

  const seventyTexts = Array.from({ length: 70 }, (_, i) => ({
    id: `t-${i}`,
    text: `Text ${i}`,
    truncated: false,
    copiedAt: 2000 + i,
    favorite: false,
    kind: "text",
  }));
  await cache.saveClipboard("desk-1", seventyTexts, 0);
  assert.equal((await cache.readClipboard("desk-1"))?.items.length, 50);

  await cache.saveClipboard(
    "desk-1",
    [{ id: "only-img", text: "", truncated: false, copiedAt: 9999, favorite: false, kind: "image", image: { width: 100, height: 100, bytes: 1234 } }],
    0,
  );
  assert.equal(await cache.readClipboard("desk-1"), null);
});

test("global size limit evicts least-recently-viewed transcripts across desktops", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cache-size-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = createFsBackend(root);
  const keys = createMemoryKeys();
  let clock = 1_700_000_000_000;
  const maxTotalBytes = 6500;
  const cache = createLocalCache({ files, keys, isDemo: () => false, now: () => (clock += 1000), maxTotalBytes });

  const pad = "x".repeat(900);
  await cache.saveTranscript("desk-A", "claudeCode", "old-1", [makeMessage(1, `A1 ${pad}`)], false);
  await cache.saveTranscript("desk-A", "claudeCode", "old-2", [makeMessage(1, `A2 ${pad}`)], false);
  await cache.saveTranscript("desk-B", "codex", "old-3", [makeMessage(1, `B3 ${pad}`)], false);

  await cache.readTranscript("desk-A", "claudeCode", "old-1");

  await cache.saveTranscript("desk-B", "codex", "new-4", [makeMessage(1, `B4 ${pad}`)], false);
  await cache.saveTranscript("desk-B", "codex", "new-5", [makeMessage(1, `B5 ${pad}`)], false);

  assert.ok(totalDiskBytes(root) <= maxTotalBytes, `expected disk bytes ${totalDiskBytes(root)} <= ${maxTotalBytes}`);
  assert.equal(await cache.readTranscript("desk-A", "claudeCode", "old-2"), null);
  assert.ok(await cache.readTranscript("desk-B", "codex", "new-5"));
});

test("oversized single transcript trims oldest messages to stay under budget and clearClipboard removes revoked clipboard", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-cache-trim-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = createFsBackend(root);
  const keys = createMemoryKeys();
  const maxTotalBytes = 3200;
  const cache = createLocalCache({ files, keys, isDemo: () => false, now: () => 1_700_000_700_000, maxTotalBytes });

  const bigMessages = Array.from({ length: 12 }, (_, i) => makeMessage(i + 1, `msg-${i + 1}-${"z".repeat(260)}`));
  await cache.saveTranscript("desk-trim", "claudeCode", "s-big", bigMessages, false);
  const loaded = await cache.readTranscript("desk-trim", "claudeCode", "s-big");
  assert.ok(loaded);
  assert.ok(loaded.messages.length >= 1 && loaded.messages.length < 12);
  assert.equal(loaded.messages.at(-1)?.seq, 12);
  assert.equal(loaded.hasMore, true);
  assert.ok(totalDiskBytes(root) <= maxTotalBytes, `expected ${totalDiskBytes(root)} <= ${maxTotalBytes}`);

  await cache.saveClipboard("desk-trim", [{ id: "c1", text: "secret clip", truncated: false, copiedAt: 1, favorite: false, kind: "text" }], 0);
  assert.ok(await cache.readClipboard("desk-trim"));
  await cache.clearClipboard("desk-trim");
  assert.equal(await cache.readClipboard("desk-trim"), null);
});

test("pure sync time, cache size, and banner resolution helpers behave predictably", () => {
  const sameDay = new Date(2026, 11, 15, 14, 5, 0).getTime();
  const sameDayNow = new Date(2026, 11, 15, 15, 30, 0).getTime();
  assert.equal(formatSyncTime(sameDay, sameDayNow), "14:05");

  const prevDay = new Date(2026, 11, 14, 9, 8, 0).getTime();
  assert.equal(formatSyncTime(prevDay, sameDayNow), "12-14 09:08");

  const prevYear = new Date(2025, 11, 14, 9, 8, 0).getTime();
  assert.equal(formatSyncTime(prevYear, sameDayNow), "2025-12-14 09:08");
  assert.equal(formatSyncTime(0, sameDayNow), "");

  assert.equal(formatCacheBytes(0), "0 KB");
  assert.equal(formatCacheBytes(512), "< 1 KB");
  assert.equal(formatCacheBytes(2048), "2 KB");
  assert.equal(formatCacheBytes(1_572_864), "1.5 MB");

  assert.equal(resolveCacheBannerTime({ online: true, cachedAt: null, lastSyncedAt: 1000, isDemo: false }), null);
  assert.equal(resolveCacheBannerTime({ online: true, cachedAt: 900, lastSyncedAt: null, isDemo: false }), 900);
  assert.equal(resolveCacheBannerTime({ online: false, cachedAt: 900, lastSyncedAt: null, isDemo: false }), 900);
  assert.equal(resolveCacheBannerTime({ online: false, cachedAt: null, lastSyncedAt: 1200, isDemo: false }), 1200);
  assert.equal(resolveCacheBannerTime({ online: false, cachedAt: 900, lastSyncedAt: 1200, isDemo: true }), null);

  assert.equal(pickOldestSyncedAt({ a: 2000, b: 1000, c: 3000 }), 1000);
  assert.equal(pickOldestSyncedAt({}), null);
});
