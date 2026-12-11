import assert from "node:assert/strict";
import { test } from "node:test";
import { withPendingApprovals } from "../../../plugins/v3/official/mobile-bridge/src/sessionCounts.ts";
import { DIRECT_OUTPUT_BYTES, RELAY_OUTPUT_BYTES, toolOutputLimit } from "../../../plugins/v3/official/mobile-bridge/src/toolOutput.ts";
import { pendingCount, pendingFromSessions, replyLine, runningMinutes } from "../../../src/mobile/src/ui/home/sessionMeta.ts";
import { diffCounts } from "../../../src/mobile/src/ui/session/toolStats.ts";

test("a working session shows whole minutes since its turn started, never zero, and nothing when idle or unknown", () => {
  const now = 10 * 60_000;
  assert.equal(runningMinutes({ light: "working", turnStartedAt: now - 4 * 60_000 - 59_000 }, now), 4);
  assert.equal(runningMinutes({ light: "working", turnStartedAt: now - 5_000 }, now), 1);
  assert.equal(runningMinutes({ light: "done", turnStartedAt: now - 60_000 }, now), null);
  assert.equal(runningMinutes({ light: "working" }, now), null);
  assert.equal(runningMinutes({ light: "working", turnStartedAt: now + 60_000 }, now), null);
});

test("an old desktop that sends none of the new fields leaves the row as it was", () => {
  const old = { key: "claude:1", provider: "claude", sessionId: "s1", title: "E113", cwd: null, light: "working", updatedAt: 1, remoteHost: null };
  assert.equal(runningMinutes(old, Date.now()), null);
  assert.equal(replyLine(old), null);
  assert.equal(pendingCount(old), 0);
  assert.equal(replyLine({ lastReply: "  Fixed\n the   port " }), "Fixed the port");
  assert.equal(pendingCount({ pendingApprovals: 2 }), 2);
  assert.equal(pendingCount({ pendingApprovals: -1 }), 0);
});

test("pending approvals are counted per provider and session, and sessions without any keep their shape", () => {
  const answer = { sessions: [{ provider: "claude", sessionId: "s1" }, { provider: "codex", sessionId: "s1" }, { provider: "claude", sessionId: "s2" }], others: [] };
  const counted = withPendingApprovals(answer, [{ agent: "claude", sessionId: "s1" }, { agent: "claude", sessionId: "s1" }, { agent: "codex", sessionId: "s1" }, { agent: "claude", sessionId: "" }, {}]);
  assert.deepEqual(counted.sessions.map((session) => session.pendingApprovals), [2, 1, undefined]);
  assert.deepEqual(Object.keys(counted.sessions[2]), ["provider", "sessionId"]);
  assert.deepEqual(withPendingApprovals(answer, []).sessions, answer.sessions);
  assert.equal(withPendingApprovals(null, []), null);
});

test("the tool card trusts the computer's line counts and falls back to its own guess from the input", () => {
  const guess = { added: ["a", "b"], removed: ["c"] };
  assert.deepEqual(diffCounts({ added: 12, removed: 0 }, guess), { added: 12, removed: 0 });
  assert.deepEqual(diffCounts({}, guess), { added: 2, removed: 1 });
  assert.deepEqual(diffCounts(undefined, guess), { added: 2, removed: 1 });
  assert.deepEqual(diffCounts({ added: 3 }, null), null);
  assert.deepEqual(diffCounts({ added: 4, removed: 1 }, null), { added: 4, removed: 1 });
});

test("before the approvals list loads, the row takes the pending count the computer put on the session", () => {
  const counts = pendingFromSessions([{ sessionId: "s1", pendingApprovals: 2 }, { sessionId: "s2" }, { sessionId: "s3", pendingApprovals: 0 }]);
  assert.deepEqual([...counts], [["s1", 2]]);
});

test("full tool output is capped per link: more on a direct link, little over the relay", () => {
  assert.equal(toolOutputLimit("lan", undefined), DIRECT_OUTPUT_BYTES);
  assert.equal(toolOutputLimit("relay", undefined), RELAY_OUTPUT_BYTES);
  assert.equal(toolOutputLimit(null, 10 * 1024 * 1024), RELAY_OUTPUT_BYTES);
  assert.equal(toolOutputLimit("lan", 4096), 4096);
});
