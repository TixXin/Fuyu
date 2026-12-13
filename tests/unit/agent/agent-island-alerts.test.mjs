import assert from "node:assert/strict";
import test from "node:test";
import { addPending, ALERT_WAITS_MS, matchAlerts, readIslandAlerts } from "../../../src/desktop/ui/features/agent-status/islandAlerts.ts";
import { normalizeSeen, readSeenTurns } from "../../../src/desktop/ui/features/agent-status/unseen.ts";

const session = (sessionId, phase) => ({ provider: "claudeCode", sessionId, phase });
const alert = (sessionId, kind, phase) => ({ kind, key: `claudeCode:${sessionId}`, phase });

test("an alert from the kernel is shown once the list shows the session the same way", () => {
  const pending = addPending([], [alert("a", "waiting", "waiting"), alert("b", "completed", "completed")], 0);
  const first = matchAlerts(pending, [session("a", "running"), session("b", "completed")], 100);
  assert.deepEqual(first.ready, [{ kind: "completed", session: session("b", "completed") }]);
  const second = matchAlerts(first.pending, [session("a", "waiting")], 200);
  assert.deepEqual(second.ready, [{ kind: "waiting", session: session("a", "waiting") }]);
  assert.deepEqual(second.pending, []);
});

test("an alert the list never catches up with is dropped, and a newer one for the session replaces it", () => {
  const pending = addPending([], [alert("a", "waiting", "waiting")], 0);
  assert.equal(matchAlerts(pending, [], ALERT_WAITS_MS - 1).pending.length, 1);
  assert.equal(matchAlerts(pending, [], ALERT_WAITS_MS).pending.length, 0);
  const replaced = addPending(pending, [alert("a", "failed", "failed")], 50);
  assert.deepEqual(replaced.map((entry) => entry.kind), ["failed"]);
});

test("malformed kernel payloads are ignored", () => {
  assert.deepEqual(readIslandAlerts(null), []);
  assert.deepEqual(readIslandAlerts({ alerts: "x" }), []);
  assert.deepEqual(readIslandAlerts({ alerts: [null, { kind: "odd", key: "k", phase: "waiting" }, alert("a", "waiting", "waiting")] }), [alert("a", "waiting", "waiting")]);
  assert.equal(readSeenTurns(null), null);
  assert.equal(readSeenTurns({ seen: {} }), null);
  assert.deepEqual(readSeenTurns({ since: 5, seen: { "claudeCode:a": 1, b: "x" } }), { since: 5, seen: normalizeSeen({ "claudeCode:a": 1 }) });
});
