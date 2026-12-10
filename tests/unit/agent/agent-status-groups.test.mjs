import assert from "node:assert/strict";
import test from "node:test";
import { nextWaitingSession, statusGroupOf } from "../../../src/desktop/ui/features/agent-status/statusGroups.ts";
import { arrangeSessions } from "../../../src/desktop/ui/features/agent-status/sessionList.ts";

const session = (sessionId, phase, extra = {}) => ({
  provider: "claudeCode", sessionId, cwd: "/work", title: sessionId, model: null, phase, lastMessage: null, updatedAt: 0, turnStartedAt: null, ...extra,
});

test("sessions fall into waiting on you, running, to review and done", () => {
  assert.equal(statusGroupOf(session("a", "waiting"), false), "need");
  assert.equal(statusGroupOf(session("b", "failed"), false), "need");
  assert.equal(statusGroupOf(session("c", "completed", { replyAsks: true }), false), "need");
  assert.equal(statusGroupOf(session("d", "running"), false), "run");
  assert.equal(statusGroupOf(session("e", "stale"), false), "run");
  assert.equal(statusGroupOf(session("f", "completed", { backgroundTasks: 2 }), true), "run");
  assert.equal(statusGroupOf(session("g", "completed"), true), "review");
  assert.equal(statusGroupOf(session("h", "completed"), false), "done");
});

test("grouping by status orders the list by the four groups and moves a session when its state changes", () => {
  const list = [session("done", "completed", { updatedAt: 9 }), session("review", "completed", { updatedAt: 8 }), session("run", "running", { updatedAt: 7 }), session("need", "waiting", { updatedAt: 1 })];
  const order = (sessions, unseen) => arrangeSessions(sessions, "recent", "status", new Set(unseen)).flatMap((group) => group.sessions.map((one) => one.sessionId));
  assert.deepEqual(order(list, ["claudeCode:review"]), ["need", "run", "review", "done"]);
  const finished = list.map((one) => (one.sessionId === "run" ? { ...one, phase: "waiting" } : one));
  assert.deepEqual(order(finished, ["claudeCode:review"]), ["run", "need", "review", "done"]);
});

test("the shortcut walks the waiting sessions in turn, oldest first, and comes back round", () => {
  const list = [session("new", "waiting", { updatedAt: 5 }), session("busy", "running"), session("old", "completed", { replyAsks: true, updatedAt: 2 }), session("gone", "waiting", { closed: true })];
  const first = nextWaitingSession(list, null);
  const second = nextWaitingSession(list, `claudeCode:${first.sessionId}`);
  const third = nextWaitingSession(list, `claudeCode:${second.sessionId}`);
  assert.deepEqual([first, second, third].map((one) => one.sessionId), ["old", "new", "old"]);
  assert.equal(nextWaitingSession(list, "claudeCode:answered").sessionId, "old");
  assert.equal(nextWaitingSession([session("busy", "running")], null), null);
});
