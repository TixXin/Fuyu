import assert from "node:assert/strict";
import test from "node:test";
import { clearlyInFront, frontQuery } from "../../../src/desktop/ui/features/agent-status/frontSessions.ts";

const ref = (sessionId, extra = {}) => ({ provider: "claudeCode", sessionId, ...extra });

test("the in-front check asks about the targets and every other open local session once", () => {
  const sessions = [ref("a"), ref("b"), ref("c", { closed: true }), ref("d", { remoteHost: "devbox" }), ref("")];
  assert.deepEqual(frontQuery([ref("a")], sessions).map((session) => session.sessionId), ["a", "b"]);
});

test("a session counts as in front only when it is alone in the front program", () => {
  assert.deepEqual(clearlyInFront(["a"], [ref("a")]), ["a"]);
  assert.deepEqual(clearlyInFront(["b"], [ref("a")]), []);
  assert.deepEqual(clearlyInFront([], [ref("a")]), []);
});

test("two sessions sharing the front terminal cannot tell which tab you are on, so neither counts", () => {
  assert.deepEqual(clearlyInFront(["a", "b"], [ref("a")]), []);
  assert.deepEqual(clearlyInFront(["a", "b"], [ref("a"), ref("b")]), []);
});
