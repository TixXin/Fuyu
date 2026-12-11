import assert from "node:assert/strict";
import test from "node:test";
import { groupSessions, inlineApprovals, pendingBySession } from "../../../src/mobile/src/ui/home/sessionGroups.ts";

const session = (sessionId, light, updatedAt) => ({ sessionId, light, updatedAt });
const shape = (sections) => sections.map((section) => [section.id, section.data.map((item) => item.sessionId)]);

test("sessions that need you come first, then running ones, then everything else", () => {
  const sessions = [
    session("done", "done", 50),
    session("working", "working", 40),
    session("needs", "needs", 10),
    session("stale", "stale", 60),
    session("yourTurn", "yourTurn", 20),
    session("failed", "failed", 30),
  ];
  assert.deepEqual(shape(groupSessions(sessions, new Map())), [
    ["needs", ["yourTurn", "needs"]],
    ["running", ["working"]],
    ["other", ["stale", "done", "failed"]],
  ]);
});

test("a pending approval pulls a session into the first group whatever its light says", () => {
  const sessions = [session("a", "working", 1), session("b", "done", 2), session("c", "working", 3)];
  const pending = pendingBySession([{ sessionId: "a" }, { sessionId: "a" }, { sessionId: "b" }]);
  assert.equal(pending.get("a"), 2);
  assert.equal(pending.get("b"), 1);
  assert.deepEqual(shape(groupSessions(sessions, pending)), [
    ["needs", ["b", "a"]],
    ["running", ["c"]],
  ]);
});

test("each group lists the most recently updated session first", () => {
  const sessions = [session("old", "working", 100), session("new", "working", 300), session("mid", "working", 200)];
  assert.deepEqual(shape(groupSessions(sessions, new Map())), [["running", ["new", "mid", "old"]]]);
});

test("a light the phone does not know yet lands in the last group instead of disappearing", () => {
  const sessions = [session("future", "somethingNew", 5), session("empty", "", 4)];
  assert.deepEqual(shape(groupSessions(sessions, new Map())), [["other", ["future", "empty"]]]);
});

test("empty groups are left out and the input list is not reordered", () => {
  const sessions = [session("b", "done", 1), session("a", "done", 2)];
  assert.deepEqual(groupSessions([], new Map()), []);
  assert.deepEqual(shape(groupSessions(sessions, new Map())), [["other", ["a", "b"]]]);
  assert.deepEqual(sessions.map((item) => item.sessionId), ["b", "a"]);
});

test("the list shows the oldest approval it can decide for each session and counts the rest", () => {
  const ask = (id, sessionId, receivedAt, kind = "permission", canDecide = true) => ({ id, sessionId, receivedAt, kind, canDecide });
  const inline = inlineApprovals([ask("late", "a", 30), ask("first", "a", 10), ask("question", "a", 5, "question"), ask("readOnly", "b", 1, "permission", false)]);
  assert.equal(inline.get("a").item.id, "first");
  assert.equal(inline.get("a").more, 2);
  assert.equal(inline.has("b"), false, "a request the phone cannot answer is not offered on the list");
});
