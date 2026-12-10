import assert from "node:assert/strict";
import test from "node:test";
import { recordRecentNotices, removeRecentNotice, syncRecentNotices, trimRecentNotices } from "../../../src/desktop/ui/features/agent-status/recentNotices.ts";
import { TEST_SESSION_PREFIX } from "../../../src/desktop/ui/features/agent-status/testNotice.ts";

const session = (sessionId, lastMessage = null) => ({
  provider: "claudeCode",
  sessionId,
  cwd: null,
  title: sessionId,
  model: null,
  effort: null,
  phase: "completed",
  lastMessage,
  updatedAt: 1000,
  host: null,
  turnStartedAt: null,
  replyMarker: null,
});

const item = (id, lastMessage = null) => ({
  key: `claudeCode:${id}`,
  kind: "completed",
  session: session(id, lastMessage),
});

test("recent notices keep newest first, deduplicate by session key, ignore test notices, and respect the limit", () => {
  let recent = recordRecentNotices([], [item("s1", "first"), item(`${TEST_SESSION_PREFIX}demo`, "skip")], 3, 100);
  assert.deepEqual(recent.map((entry) => entry.session.sessionId), ["s1"]);

  recent = recordRecentNotices(recent, [item("s2", "second"), item("s3", "third")], 3, 200);
  assert.deepEqual(recent.map((entry) => entry.session.sessionId), ["s2", "s3", "s1"]);

  recent = recordRecentNotices(recent, [item("s1", "updated"), item("s4", "fourth")], 3, 300);
  assert.deepEqual(recent.map((entry) => entry.session.sessionId), ["s1", "s4", "s2"]);
  assert.equal(recent[0].session.lastMessage, "updated");

  assert.deepEqual(trimRecentNotices(recent, 2).map((entry) => entry.session.sessionId), ["s1", "s4"]);
  assert.deepEqual(trimRecentNotices(recent, 0), []);
  assert.deepEqual(removeRecentNotice(recent, "claudeCode:s4").map((entry) => entry.session.sessionId), ["s1", "s2"]);
});

test("recalled notices are never re-added to recent notices when dismissed", () => {
  const existing = recordRecentNotices([], [item("s1", "first")], 5, 100);
  const after = recordRecentNotices(existing, [{ ...item("s2", "recalled"), recalled: true }], 5, 200);
  assert.deepEqual(after.map((entry) => entry.session.sessionId), ["s1"]);
});

test("syncing recent notices picks up live updates while preserving the captured last message if cleared", () => {
  const recent = recordRecentNotices([], [item("s1", "saved summary"), item("s2", "old")], 5, 100);
  const synced = syncRecentNotices(recent, [session("s1", null), session("s2", "fresh summary")]);
  assert.equal(synced[0].session.lastMessage, "saved summary");
  assert.equal(synced[1].session.lastMessage, "fresh summary");
});
