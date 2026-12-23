import assert from "node:assert/strict";
import test from "node:test";
import { runTodoApiCall } from "../../../src/desktop/ui/features/todos/apiCommands.ts";
import { dispatchLocalApiRequest } from "../../../src/desktop/ui/features/plugin-kernel/island-bridge/dispatch.ts";
import { showLocalApiNotice } from "../../../src/desktop/ui/features/plugin-kernel/island-bridge/notice.ts";

const todo = (id, title, completed = false) => ({ id, title, completed, createdAt: 1 });
const state = (overrides = {}) => ({
  date: "2026-11-04",
  todos: [todo("a", "First"), todo("b", "Second", true)],
  scheduledTodos: [],
  activeTodoId: "a",
  dailyNote: "line one",
  archives: [],
  ...overrides,
});
const create = { id: "new-id", now: 42 };
const run = (method, params, current = state()) => runTodoApiCall(method, params, current, create);

test("todos.list returns the day, todos, scheduled todos and the active todo", () => {
  const { result, change } = run("todos.list", null);
  assert.equal(change, undefined);
  assert.deepEqual(result, {
    ok: true,
    data: { date: "2026-11-04", todos: state().todos, scheduled: [], activeTodoId: "a" },
  });
});

test("todos.add puts a trimmed todo at the top of today's list", () => {
  const { result, change } = run("todos.add", { title: "  Call Bob  " });
  const added = { id: "new-id", title: "Call Bob", completed: false, createdAt: 42 };
  assert.deepEqual(result, { ok: true, data: added });
  assert.deepEqual(change.todos, [added, ...state().todos]);
});

test("todos.add with today's date adds to the list and a later date schedules it", () => {
  assert.equal(run("todos.add", { title: "x", date: "2026-11-04" }).change.todos.length, 3);
  const later = run("todos.add", { title: "x", date: "2026-11-09" });
  assert.deepEqual(later.change, { schedule: { title: "x", date: "2026-11-09" } });
  const laterWithNote = run("todos.add", { title: "x", date: "2026-11-09", note: "截图摘要 ![截图](</kept/a.png>)" });
  assert.deepEqual(laterWithNote.change, { schedule: { title: "x", date: "2026-11-09", note: "截图摘要 ![截图](</kept/a.png>)" } });
});

test("todos.add takes an optional note of at most 1000 characters", () => {
  assert.equal(run("todos.add", { title: "x", note: "![截图](</k/a.png>)" }).result.data.note, "![截图](</k/a.png>)");
  assert.equal("note" in run("todos.add", { title: "x", note: "  " }).result.data, false);
  for (const note of [3, "x".repeat(1001)]) assert.equal(run("todos.add", { title: "x", note }).result.status, 400);
});

test("todos.add rejects bad titles and dates", () => {
  for (const params of [{}, { title: "  " }, { title: 3 }, { title: "x".repeat(501) }, null, []]) {
    assert.equal(run("todos.add", params).result.status, 400, JSON.stringify(params));
  }
  assert.equal(run("todos.add", { title: "x", date: "11/09/2026" }).result.status, 400);
  assert.equal(run("todos.add", { title: "x", date: "2026-11-03" }).result.status, 400);
});

test("todos.update changes only the given fields", () => {
  const { result, change } = run("todos.update", { id: "a", completed: true });
  assert.deepEqual(result.data, { ...todo("a", "First"), completed: true });
  assert.deepEqual(change.todos[1], state().todos[1]);

  const renamed = run("todos.update", { id: "b", title: " New " });
  assert.equal(renamed.result.data.title, "New");
  assert.equal(renamed.result.data.completed, true);
});

test("todos.update adds focus minutes, capped by the time since the last ones were added", () => {
  const first = run("todos.update", { id: "a", addFocusMinutes: 25 });
  assert.deepEqual(first.result.data, { ...todo("a", "First"), focusMinutes: 25, focusedAt: 42 });
  assert.deepEqual(first.change.todos[0], first.result.data);
  const again = runTodoApiCall("todos.update", { id: "a", addFocusMinutes: 25 }, state({ todos: first.change.todos }), { id: "", now: 42 + 4 * 60_000 });
  assert.equal(again.result.data.focusMinutes, 29);
  for (const addFocusMinutes of [0, -5, 1.5, 601, "25", null]) {
    assert.equal(run("todos.update", { id: "a", addFocusMinutes }).result.status, 400, JSON.stringify(addFocusMinutes));
  }
});

test("todos.update and todos.remove report unknown ids and bad fields", () => {
  assert.equal(run("todos.update", { id: "zzz", completed: true }).result.status, 404);
  assert.equal(run("todos.update", { id: "a", completed: "yes" }).result.status, 400);
  assert.equal(run("todos.update", { id: "a", title: "" }).result.status, 400);
  assert.equal(run("todos.remove", { id: "zzz" }).result.status, 404);
});

test("todos.remove drops the todo", () => {
  const { result, change } = run("todos.remove", { id: "a" });
  assert.deepEqual(result, { ok: true, data: { id: "a" } });
  assert.deepEqual(change.todos.map(item => item.id), ["b"]);
});

test("todos.get, todos.update and todos.remove also work on scheduled todos and move across lists", () => {
  const withScheduled = state({
    scheduledTodos: [{ id: "s1", title: "Future", date: "2026-11-10", createdAt: 5 }],
  });
  assert.equal(run("todos.get", { id: "s1" }, withScheduled).result.data.title, "Future");
  assert.equal(run("todos.get", { id: "missing" }, withScheduled).result.status, 404);

  const edited = run("todos.update", { id: "s1", title: "  Future 2  ", date: "2026-11-12", project: "work", note: "n" }, withScheduled);
  assert.equal(edited.result.ok, true);
  assert.deepEqual(edited.result.data, { id: "s1", title: "Future 2", date: "2026-11-12", createdAt: 5, project: "work", note: "n" });
  assert.equal(edited.change.scheduledTodos[0].date, "2026-11-12");

  assert.equal(run("todos.update", { id: "s1", completed: true }, withScheduled).result.status, 400);
  assert.equal(run("todos.update", { id: "s1", addFocusMinutes: 5 }, withScheduled).result.status, 400);

  const promoted = run("todos.update", { id: "s1", date: "2026-11-04", completed: true }, withScheduled);
  assert.equal(promoted.result.data.completed, true);
  assert.equal(promoted.change.todos[0].id, "s1");
  assert.deepEqual(promoted.change.scheduledTodos, []);
  assert.equal(promoted.change.completed.id, "s1");

  const postponed = run("todos.update", { id: "a", date: "2026-11-09" }, withScheduled);
  assert.equal(postponed.result.data.date, "2026-11-09");
  assert.deepEqual(postponed.change.todos.map(item => item.id), ["b"]);
  assert.deepEqual(postponed.change.scheduledTodos.map(item => item.id), ["a", "s1"]);

  assert.equal(run("todos.update", { id: "b", date: "2026-11-09" }, withScheduled).result.status, 400);

  const removed = run("todos.remove", { id: "s1" }, withScheduled);
  assert.deepEqual(removed.result, { ok: true, data: { id: "s1" } });
  assert.deepEqual(removed.change.scheduledTodos, []);
});

test("source and externalId support idempotent upsert and filtering", () => {
  assert.equal(run("todos.add", { title: "x", source: "ticktick" }).result.status, 400);
  assert.equal(run("todos.add", { title: "x", externalId: "id-1" }).result.status, 400);
  assert.equal(run("todos.list", { externalId: "id-1" }).result.status, 400);

  const syncedState = state({
    scheduledTodos: [{ id: "s-ext", title: "Old", date: "2026-11-10", createdAt: 7, source: "ticktick", externalId: "tt:1" }],
  });
  const upserted = run("todos.add", { title: "Updated", date: "2026-11-04", source: "ticktick", externalId: "tt:1" }, syncedState);
  assert.equal(upserted.result.data.id, "s-ext");
  assert.equal(upserted.result.data.title, "Updated");
  assert.equal(upserted.change.todos[0].id, "s-ext");
  assert.deepEqual(upserted.change.scheduledTodos, []);

  const filtered = run("todos.list", { source: "ticktick", externalId: "tt:1" }, syncedState);
  assert.equal(filtered.result.data.todos.length, 0);
  assert.equal(filtered.result.data.scheduled.length, 1);
  assert.equal(filtered.result.data.scheduled[0].id, "s-ext");
});

test("note.get and note.set read, replace and append the daily note", () => {
  assert.deepEqual(run("note.get").result.data, { date: "2026-11-04", note: "line one" });
  assert.equal(run("note.set", { note: "fresh" }).change.dailyNote, "fresh");
  assert.equal(run("note.set", { append: "line two" }).change.dailyNote, "line one\nline two");
  assert.equal(run("note.set", { append: "only" }, state({ dailyNote: "" })).change.dailyNote, "only");
  assert.equal(run("note.set", { append: "next" }, state({ dailyNote: "line one\n" })).change.dailyNote, "line one\nnext", "a note that ends with a line break gets no empty line");
  assert.equal(run("note.set", { append: "only" }, state({ dailyNote: "\n \n" })).change.dailyNote, "only", "a note of blank lines counts as empty");
  assert.equal(run("note.set", { append: "" }).change.dailyNote, "line one");
  assert.equal(run("note.set", {}).result.status, 400);
  assert.equal(run("note.set", { note: "a", append: "b" }).result.status, 400);
});

test("dispatch finds handlers by own name and turns throws into 500", async () => {
  const handlers = {
    "todos.list": () => ({ ok: true, data: 1 }),
    "todos.add": async () => ({ ok: true, data: 2 }),
    broken: () => {
      throw new Error("boom");
    },
  };
  assert.deepEqual(await dispatchLocalApiRequest(handlers, "todos.list", null), { ok: true, data: 1 });
  assert.deepEqual(await dispatchLocalApiRequest(handlers, "todos.add", null), { ok: true, data: 2 });
  assert.deepEqual(await dispatchLocalApiRequest(handlers, "broken", null), { ok: false, status: 500, error: "boom" });
  assert.equal((await dispatchLocalApiRequest(handlers, "toString", null)).status, 404);
  assert.equal((await dispatchLocalApiRequest(handlers, "missing", null)).status, 404);
});

test("other days come from the archives and the scheduled list, like src/desktop/tauri/src/todos/history.rs", () => {
  const history = state({
    scheduledTodos: [{ id: "s", title: "Later", date: "2026-11-20", createdAt: 1 }],
    archives: [
      { date: "2026-11-02", todos: [todo("x", "Old", true)], dailyNote: "那天", savedAt: 0, savedToDisk: false },
      { date: "2026-11-01", todos: [], dailyNote: " ", savedAt: 0, savedToDisk: false },
    ],
  });
  assert.equal(run("todos.list", { date: "2026-11-04" }, history).result.data.todos.length, 2);
  assert.deepEqual(run("todos.list", { date: "2026-11-02" }, history).result.data, { date: "2026-11-02", todos: [todo("x", "Old", true)], scheduled: [], activeTodoId: null, archived: true });
  assert.equal(run("todos.list", { date: "2026-11-20" }, history).result.data.scheduled[0].id, "s");
  assert.equal(run("todos.list", { date: "2026-11-03" }, history).result.status, 404);
  assert.equal(run("todos.list", { date: "11/02" }, history).result.status, 400);
  assert.equal(run("note.get", { date: "2026-11-02" }, history).result.data.note, "那天");
  assert.equal(run("note.get", { date: "2026-11-20" }, history).result.status, 400);
  assert.deepEqual(run("todos.days", { from: "2026-11-01", to: "2026-11-30" }, history).result.data.days, [
    { date: "2026-11-01", total: 0, completed: 0, hasNote: false, archived: true },
    { date: "2026-11-02", total: 1, completed: 1, hasNote: true, archived: true },
    { date: "2026-11-04", total: 2, completed: 1, hasNote: true, archived: false },
  ]);
  assert.equal(run("todos.days", { from: "2026-11-09", to: "2026-11-01" }, history).result.status, 400);
});

test("a local API message is shown under its sender's name, and a muted sender is remembered but not shown", async () => {
  const shown = [];
  const remembered = [];
  const deps = (muted) => ({
    remember: (sender) => remembered.push(sender),
    muted: (sender) => muted.includes(sender),
    show: (notice) => (shown.push(notice), { shown: true }),
    now: () => 77,
  });
  const params = { source: "local-api/ci", name: "CI", title: "Build passed", body: "main is green", durationMs: 8000 };

  assert.deepEqual(await showLocalApiNotice(params, deps([])), { ok: true, data: { shown: true, receivedAt: 77 } });
  assert.deepEqual(shown, [{ pluginId: "local-api/ci", pluginName: { "zh-CN": "CI", en: "CI" }, title: "Build passed", body: "main is green", durationMs: 8000, actions: [] }]);

  assert.deepEqual(await showLocalApiNotice(params, deps(["local-api/ci"])), { ok: true, data: { shown: false, receivedAt: 77 } });
  assert.equal(shown.length, 1);
  assert.deepEqual(remembered, ["local-api/ci", "local-api/ci"]);

  const bad = await showLocalApiNotice({ source: "local-api/ci", title: "x" }, deps([]));
  assert.equal(bad.ok, false);
  assert.equal(bad.status, 400);
  assert.equal(shown.length, 1);
});

test("the settings page lists only the local API's own senders and its example can send a message", async () => {
  const { localApiSenders } = await import("../../../src/desktop/ui/features/local-api/senders.ts");
  const { localApiExample } = await import("../../../src/desktop/ui/features/local-api/example.ts");
  assert.deepEqual(
    localApiSenders("local-api", ["dev.example.sync", "local-api/ci", "local-api/"], ["local-api/backup", "local-api/ci", "other/ci"]),
    [{ id: "local-api/backup", source: "backup", muted: true }, { id: "local-api/ci", source: "ci", muted: true }],
  );
  assert.deepEqual(localApiSenders("local-api", ["local-api/ci"], []), [{ id: "local-api/ci", source: "ci", muted: false }]);

  const input = { url: "http://127.0.0.1:39271/v1", configPath: "/data/local-api.json" };
  for (const windows of [true, false]) {
    const health = localApiExample({ ...input, windows });
    const notice = localApiExample({ ...input, windows, notify: true });
    assert.ok(health.includes("/v1/health") && !health.includes("/v1/notify"));
    assert.ok(notice.includes("http://127.0.0.1:39271/v1/notify") && !notice.includes("/v1/health"));
    assert.deepEqual(JSON.parse(notice.match(/'(\{.*\})'/)[1]), { source: "demo", name: "Demo", title: "Hello from the local API" });
    assert.ok(notice.includes("/data/local-api.json") && !/[0-9a-f]{64}/.test(notice));
    const activity = localApiExample({ ...input, windows, notify: true, activity: true });
    assert.ok(activity.includes("http://127.0.0.1:39271/v1/activities/demo") && activity.includes("/v1/activities/demo/wait") && !activity.includes("/v1/notify"));
    const body = JSON.parse(activity.match(/'(\{.*\})'/)[1]);
    assert.match(body.source, /^[a-z0-9-]{1,32}$/);
    assert.ok(body.title && body.progress >= 0 && body.progress <= 1 && body.buttons.length === 1 && /^[a-z0-9_-]{1,32}$/.test(body.buttons[0].id));
  }
});
