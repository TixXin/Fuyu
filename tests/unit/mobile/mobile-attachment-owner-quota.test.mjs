import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { existsSync, mkdtempSync, rmSync, statSync, utimesSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { toBase64Url } from "../../../packages/mobile-client/src/index.mjs";
import { SessionAttachmentStore } from "../../../plugins/v3/official/mobile-bridge/src/sessionAttachments.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-att-owner-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const callerOf = (deviceId) => ({ deviceId, session: { link: { kind: "lan" } } });
const ref = (sessionId) => ({ provider: "claudeCode", sessionId });

async function upload(store, caller, sessionId, size) {
  const bytes = randomBytes(size);
  const start = await store.start({ ...ref(sessionId), name: "a.bin", bytes: size, mime: "application/octet-stream", kind: "file" }, caller);
  for (let index = 0; index < start.chunks; index += 1) {
    const slice = bytes.subarray(index * start.chunkBytes, Math.min(size, (index + 1) * start.chunkBytes));
    await store.chunk({ upload: start.upload, index, data: toBase64Url(slice) }, caller);
  }
  return store.done({ upload: start.upload }, caller);
}

function age(path, clock) {
  utimesSync(path, new Date(clock - 120_000), new Date(clock - 120_000));
}

test("a full total quota never evicts another phone's attachment, only the uploading phone's own old ones", async () => {
  let clock = 1_734_200_000_000;
  const store = new SessionAttachmentStore(mkdtempSync(join(scratch, "own-")), { now: () => clock, maxSessionBytes: 10_000, maxTotalBytes: 6000, activeGraceMs: 60_000 });
  const phoneA = callerOf("phone-a");
  const phoneB = callerOf("phone-b");
  const a = await upload(store, phoneA, "s-a", 3000);
  const b = await upload(store, phoneB, "s-b", 3000);
  const pathA = store.resolveForPrompt("phone-a", ref("s-a"), [{ id: a.attachment.id }])[0].path;
  const pathB = store.resolveForPrompt("phone-b", ref("s-b"), [{ id: b.attachment.id }])[0].path;
  clock += 120_000;
  age(pathA, clock);
  age(pathB, clock);

  await assert.rejects(store.start({ ...ref("s-c"), name: "c.bin", bytes: 2000 }, callerOf("phone-c")), (error) => error.code === "QUOTA_EXCEEDED");
  assert.equal(existsSync(pathA) && existsSync(pathB), true, "a phone with nothing of its own must not delete anyone else's file");

  await upload(store, phoneB, "s-b2", 2000);
  assert.equal(existsSync(pathB), false, "the uploading phone's own old attachment is the one reclaimed");
  assert.equal(existsSync(pathA), true, "another phone's attachment survives");
});

test("attachment files and their session directory are private to the current user", async (t) => {
  const store = new SessionAttachmentStore(mkdtempSync(join(scratch, "mode-")));
  const done = await upload(store, callerOf("phone-a"), "s-1", 100);
  const path = store.resolveForPrompt("phone-a", ref("s-1"), [{ id: done.attachment.id }])[0].path;
  if (process.platform === "win32") return t.skip("POSIX modes do not exist on Windows; the plugin data folder inherits the user's own ACL");
  assert.equal(statSync(path).mode & 0o077, 0);
  assert.equal(statSync(dirname(path)).mode & 0o077, 0);
});
