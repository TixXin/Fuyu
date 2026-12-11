import assert from "node:assert/strict";
import test from "node:test";
import { alertKind, detectAlerts, phasesOf } from "../../../src/desktop/ui/features/agent-status/alerts.ts";

const session = (sessionId, phase) => ({
  provider: "claudeCode", sessionId, cwd: null, title: sessionId, model: null, effort: null,
  phase, lastMessage: null, updatedAt: 0, host: null, turnStartedAt: null,
});
const ALL = { started: "everyTurn", completed: true, failed: true, waiting: true };

test("a turn that ends, fails or asks the user alerts once", () => {
  assert.equal(alertKind("running", "completed"), "completed");
  assert.equal(alertKind("waiting", "completed"), "completed");
  assert.equal(alertKind("stale", "completed"), "completed");
  assert.equal(alertKind("running", "failed"), "failed");
  assert.equal(alertKind("running", "waiting"), "waiting");
  assert.equal(alertKind("completed", "completed"), null);
  assert.equal(alertKind("waiting", "waiting"), null);
  assert.equal(alertKind("failed", "failed"), null);
  assert.equal(alertKind("running", "stale"), null);
});

test("a session seen for the first time alerts when it is waiting or working", () => {
  assert.equal(alertKind(undefined, "waiting"), "waiting");
  assert.equal(alertKind(undefined, "completed"), null);
  assert.equal(alertKind(undefined, "failed"), null);
  assert.equal(alertKind(undefined, "running"), "started");
});

test("alerts come from the change since the last look, of the kinds switched on", () => {
  const before = [session("a", "running"), session("b", "running"), session("c", "completed")];
  assert.deepEqual(detectAlerts(null, before, ALL), []);
  const after = [session("a", "completed"), session("b", "waiting"), session("c", "completed"), session("d", "waiting")];
  const alerts = detectAlerts(phasesOf(before), after, ALL);
  assert.deepEqual(alerts.map(({ kind, session }) => `${kind}:${session.sessionId}`), ["completed:a", "waiting:b", "waiting:d"]);
  const onlyWaiting = detectAlerts(phasesOf(before), after, { ...ALL, completed: false });
  assert.deepEqual(onlyWaiting.map(({ session }) => session.sessionId), ["b", "d"]);
  assert.deepEqual(detectAlerts(phasesOf(after), after, ALL), []);
});

test("a turn starts when a finished session runs again, not when a stalled or answered one does", () => {
  assert.equal(alertKind("completed", "running"), "started");
  assert.equal(alertKind("failed", "running"), "started");
  assert.equal(alertKind("stale", "running"), null);
  assert.equal(alertKind("waiting", "running"), null);
  assert.equal(alertKind("running", "running"), null);
});

test("starts alert every turn, for new sessions only, or never", () => {
  const first = phasesOf([session("a", "completed")]);
  const withB = [session("a", "completed"), session("b", "running")];
  const started = (previous, sessions, mode) =>
    detectAlerts(previous, sessions, { ...ALL, started: mode }).filter(({ kind }) => kind === "started").map(({ session }) => session.sessionId);
  assert.deepEqual(started(first, withB, "everyTurn"), ["b"]);
  assert.deepEqual(started(first, withB, "newSession"), ["b"]);
  assert.deepEqual(started(first, withB, "off"), []);
  const bWorked = phasesOf(withB, first);
  const bDone = phasesOf([session("a", "completed"), session("b", "completed")], bWorked);
  const nextTurns = [session("a", "running"), session("b", "running")];
  assert.deepEqual(started(bDone, nextTurns, "everyTurn"), ["a", "b"]);
  assert.deepEqual(started(bDone, nextTurns, "newSession"), []);
  const fresh = [session("a", "completed"), session("b", "completed"), session("c", "completed")];
  const cAppears = phasesOf(fresh, bDone);
  assert.deepEqual(started(cAppears, [session("a", "completed"), session("b", "completed"), session("c", "running")], "newSession"), ["c"]);
});

test("the reply status marker decides how a finished turn alerts", () => {
  assert.equal(alertKind("running", "completed", "yourTurn"), "waiting");
  assert.equal(alertKind("running", "completed", "background"), null);
  assert.equal(alertKind("running", "completed", "done"), "completed");
  assert.equal(alertKind("completed", "completed", "yourTurn"), null);
  assert.equal(alertKind("running", "failed", "yourTurn"), "failed");

  const before = [session("a", "running"), session("b", "running"), session("c", "running")];
  const after = [
    { ...session("a", "completed"), replyMarker: "yourTurn" },
    { ...session("b", "completed"), replyMarker: "background" },
    { ...session("c", "completed"), replyMarker: "done" },
  ];
  const alerts = detectAlerts(phasesOf(before), after, ALL);
  assert.deepEqual(alerts.map(({ kind, session }) => `${kind}:${session.sessionId}`), ["waiting:a", "completed:c"]);
  const noWaiting = detectAlerts(phasesOf(before), after, { ...ALL, waiting: false });
  assert.deepEqual(noWaiting.map(({ session }) => session.sessionId), ["c"]);
});

test("waking a turn that waited on its background task does not alert as a start", () => {
  const looks = [
    [session("a", "running")],
    [{ ...session("a", "completed"), replyMarker: "background" }],
    [session("a", "running")],
    [{ ...session("a", "completed"), backgroundTasks: 1 }],
    [session("a", "running")],
    [{ ...session("a", "completed"), replyMarker: "done" }],
  ];
  let phases = phasesOf(looks[0]);
  const alerts = [];
  for (const look of looks.slice(1)) {
    alerts.push(...detectAlerts(phases, look, ALL).map(({ kind }) => kind));
    phases = phasesOf(look, phases);
  }
  assert.deepEqual(alerts, ["completed"]);

  for (const ending of ["done", "yourTurn"]) {
    const ended = phasesOf([{ ...session("b", "completed"), replyMarker: ending }]);
    assert.deepEqual(detectAlerts(ended, [session("b", "running")], ALL).map(({ kind }) => kind), ["started"], ending);
  }
});

test("without a marker, a finished reply that asks something alerts as waiting", () => {
  const before = [session("a", "running"), session("b", "running"), session("c", "running")];
  const after = [
    { ...session("a", "completed"), replyAsks: true },
    { ...session("b", "completed"), replyAsks: false },
    { ...session("c", "completed"), replyAsks: true, replyMarker: "done" },
  ];
  const alerts = detectAlerts(phasesOf(before), after, ALL);
  assert.deepEqual(alerts.map(({ kind, session }) => `${kind}:${session.sessionId}`), ["waiting:a", "completed:b", "completed:c"]);
});

const NOW = 1_800_000_000_000;
const done = (sessionId, turnStartedAt, updatedAt, lastMessage = "ok", extra = {}) => ({
  ...session(sessionId, "completed"), turnStartedAt, updatedAt, lastMessage, ...extra,
});
const look = (previous, sessions, kinds = ALL) =>
  detectAlerts(previous, sessions, kinds, NOW).map(({ kind, session }) => `${kind}:${session.sessionId}`);

test("a whole turn between two looks alerts once, by its newer turn start", () => {
  const first = [done("a", NOW - 60_000, NOW - 50_000)];
  const seen = phasesOf(first, null, NOW);
  const next = [done("a", NOW - 8000, NOW - 2000, "ok")];
  assert.deepEqual(look(seen, next), ["completed:a"]);
  const after = phasesOf(next, seen, NOW);
  assert.deepEqual(look(after, next), [], "same turn again");
  assert.deepEqual(look(after, [done("a", NOW - 8000, NOW - 500, "renamed", { title: "renamed" })]), [], "same turn, newer write");
  assert.deepEqual(look(after, [done("a", NOW - 8000, NOW - 2000)], { ...ALL, completed: false }), []);
});

test("without a turn start, a newer write with a new reply counts as a finished turn", () => {
  const seen = phasesOf([done("a", null, NOW - 60_000, "first")], null, NOW);
  assert.deepEqual(look(seen, [done("a", null, NOW - 1000, "second")]), ["completed:a"]);
  assert.deepEqual(look(seen, [done("a", null, NOW - 1000, "first")]), [], "only the write time moved");
  assert.deepEqual(look(seen, [done("a", null, NOW - 60_000, "second")]), [], "not newer");
});

test("on the first look only turns finished in the last 15 seconds alert", () => {
  const sessions = [
    done("fresh", NOW - 9000, NOW - 5000),
    done("old", NOW - 90_000, NOW - 60_000),
    session("busy", "running"),
    session("asks", "waiting"),
  ];
  assert.deepEqual(look(null, sessions), ["completed:fresh"]);
  assert.deepEqual(look(phasesOf(sessions, null, NOW), sessions), []);
  const known = phasesOf([session("x", "running")], null, NOW);
  assert.deepEqual(look(known, [session("x", "running"), done("new", NOW - 4000, NOW - 1000), done("stale", NOW - 40_000, NOW - 30_000)]), ["completed:new"]);
  assert.deepEqual(look(known, [session("x", "running"), done("doubao-1", null, NOW, null, { provider: "doubao" })]), []);
});

test("a turn finished between looks keeps its ending marker", () => {
  const seen = phasesOf([done("a", NOW - 60_000, NOW - 50_000), done("b", NOW - 60_000, NOW - 50_000)], null, NOW);
  const next = [
    done("a", NOW - 5000, NOW - 1000, "ok", { replyMarker: "yourTurn" }),
    done("b", NOW - 5000, NOW - 1000, "ok", { replyMarker: "background" }),
  ];
  assert.deepEqual(look(seen, next), ["waiting:a"]);
  assert.deepEqual(look(null, next), ["waiting:a"]);
});

test("reminders: once per wait, after the delay, for sessions still waiting on the user", async () => {
  const { isWaitingOnUser, takeDueReminders } = await import("../../../src/desktop/ui/features/agent-status/alerts.ts");
  const { reminderSound } = await import("../../../src/desktop/ui/features/agent-status/sounds/events.ts");
  assert.equal(isWaitingOnUser(session("a", "waiting")), true);
  assert.equal(isWaitingOnUser({ ...session("a", "completed"), replyMarker: "yourTurn" }), true);
  assert.equal(isWaitingOnUser({ ...session("a", "completed"), replyMarker: "done" }), false);
  assert.equal(isWaitingOnUser(session("a", "running")), false);

  const state = { since: new Map(), reminded: new Set() };
  const ids = (due) => due.map((one) => one.sessionId);
  assert.deepEqual(ids(takeDueReminders(state, [session("w", "waiting"), session("r", "running")], 1000, 60_000)), []);
  assert.deepEqual(ids(takeDueReminders(state, [session("w", "waiting")], 60_999, 60_000)), []);
  assert.deepEqual(ids(takeDueReminders(state, [session("w", "waiting")], 61_000, 60_000)), ["w"]);
  assert.deepEqual(ids(takeDueReminders(state, [session("w", "waiting")], 500_000, 60_000)), [], "once per wait");
  takeDueReminders(state, [session("w", "running")], 500_000, 60_000);
  assert.equal(state.since.size, 0);
  assert.deepEqual(ids(takeDueReminders(state, [session("w", "waiting")], 600_000, 60_000)), []);
  assert.deepEqual(ids(takeDueReminders(state, [session("w", "waiting")], 660_000, 60_000)), ["w"]);
  const fresh = { since: new Map(), reminded: new Set() };
  const looked = (one) => one.sessionId === "w";
  takeDueReminders(fresh, [session("w", "waiting"), session("v", "waiting")], 0, 60_000, looked);
  assert.deepEqual(ids(takeDueReminders(fresh, [session("w", "waiting"), session("v", "waiting")], 61_000, 60_000, looked)), ["v"]);

  assert.equal(reminderSound({ ...session("a", "waiting"), currentTool: { name: "AskUserQuestion", detail: null } }), "question");
  assert.equal(reminderSound({ ...session("a", "waiting"), currentTool: { name: "ask_question", detail: "Which port?" } }), "question");
  assert.equal(reminderSound({ ...session("a", "completed"), replyMarker: "yourTurn" }), "question");
  assert.equal(reminderSound({ ...session("a", "waiting"), currentTool: { name: "Bash", detail: "ls" } }), "approval");
});

test("approval and question auto-expand switches filter waiting alerts independently and migrate legacy agentAlertWaiting", async () => {
  const { alertKindsOf, waitingAllowed, waitingCategory } = await import("../../../src/desktop/ui/features/agent-status/alerts.ts");
  const { normalizeAgentSettings } = await import("../../../src/desktop/ui/lib/settings/agentSettings.ts");

  const approvalSession = { ...session("perm", "waiting"), currentTool: { name: "Bash", detail: "npm test" } };
  const questionToolSession = { ...session("ask", "waiting"), currentTool: { name: "AskUserQuestion", detail: null } };
  const yourTurnSession = { ...session("turn", "completed"), replyMarker: "yourTurn" };

  assert.equal(waitingCategory(approvalSession), "approval");
  assert.equal(waitingCategory(questionToolSession), "question");
  assert.equal(waitingCategory(yourTurnSession), "question");

  const before = [session("perm", "running"), session("ask", "running"), session("turn", "running")];
  const after = [approvalSession, questionToolSession, yourTurnSession];

  const approvalOnly = alertKindsOf({
    agentAlertStarted: "off",
    agentAlertCompleted: true,
    agentAlertFailed: true,
    agentAlertWaiting: true,
    agentAlertApproval: true,
    agentAlertQuestion: false,
  });
  assert.deepEqual(
    detectAlerts(phasesOf(before), after, approvalOnly).map(({ session: s }) => s.sessionId),
    ["perm"],
  );
  assert.equal(waitingAllowed(approvalSession, approvalOnly), true);
  assert.equal(waitingAllowed(questionToolSession, approvalOnly), false);
  assert.equal(waitingAllowed(yourTurnSession, approvalOnly), false);

  const questionOnly = alertKindsOf({
    agentAlertStarted: "off",
    agentAlertCompleted: true,
    agentAlertFailed: true,
    agentAlertWaiting: true,
    agentAlertApproval: false,
    agentAlertQuestion: true,
  });
  assert.deepEqual(
    detectAlerts(phasesOf(before), after, questionOnly).map(({ session: s }) => s.sessionId),
    ["ask", "turn"],
  );

  const legacyOff = normalizeAgentSettings({ agentAlertWaiting: false });
  assert.deepEqual([legacyOff.agentAlertApproval, legacyOff.agentAlertQuestion, legacyOff.agentAlertWaiting], [false, false, false]);
  const split = normalizeAgentSettings({ agentAlertWaiting: false, agentAlertApproval: true, agentAlertQuestion: false });
  assert.deepEqual([split.agentAlertApproval, split.agentAlertQuestion, split.agentAlertWaiting], [true, false, true]);
});
