import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import * as storageModule from "../../../src/desktop/ui/features/todos/storage.ts";
import * as todoPrefsModule from "../../../src/desktop/ui/features/todos/todoPrefs.ts";
import * as todoStoreModule from "../../../src/desktop/ui/features/todos/todoStore.ts";

const TODOS_DIR = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../../src/desktop/ui/features/todos");
const SHARED_MODULES = new Map([
  [path.join(TODOS_DIR, "storage.ts"), storageModule],
  [path.join(TODOS_DIR, "todoPrefs.ts"), todoPrefsModule],
  [path.join(TODOS_DIR, "todoStore.ts"), todoStoreModule],
]);

function resolveTsPath(fromDir, request) {
  const base = path.resolve(fromDir, request);
  for (const candidate of [base, `${base}.ts`, `${base}.tsx`, path.join(base, "index.ts")]) {
    if (existsSync(candidate)) return candidate;
  }
  throw new Error(`Cannot resolve ${request} from ${fromDir}`);
}

function createTodoHooksHarness({ initialDate, initialTodos = [], initialArchives = [], initialDailyNote = "", saveDirectory = "" }) {
  let now = new Date(`${initialDate}T10:00:00`).getTime();
  let currentDate = initialDate;
  let todos = initialTodos;
  let dailyNote = initialDailyNote;
  let prefs = todoPrefsModule.normalizeTodoPrefs(todoPrefsModule.DEFAULT_TODO_PREFS);
  let cursor = 0;
  let dirty = false;
  let seq = 0;
  let pending = [];
  let visibilityTick = null;
  let revisionSeq = 1;
  let archiveWrites = 0;
  const savedMarkdown = [];
  const slots = [];
  const timers = new Map();
  const storageValues = new Map(saveDirectory ? [[storageModule.TODO_SAVE_DIRECTORY_STORAGE_KEY, saveDirectory]] : []);

  class FakeDate extends Date {
    constructor(...values) { super(...(values.length === 0 ? [now] : values)); }
    static now() { return now; }
  }

  const win = {
    localStorage: {
      getItem: (key) => (storageValues.has(key) ? storageValues.get(key) : null),
      setItem: (key, value) => storageValues.set(key, String(value)),
      removeItem: (key) => storageValues.delete(key),
    },
    crypto: globalThis.crypto,
    addEventListener() {},
    removeEventListener() {},
    setTimeout(cb, delay = 0) { const id = ++seq; timers.set(id, { at: now + delay, cb }); return id; },
    clearTimeout(id) { timers.delete(id); },
  };
  const prevWindow = Object.getOwnPropertyDescriptor(globalThis, "window");
  Object.defineProperty(globalThis, "window", { configurable: true, value: win });

  todoStoreModule.switchToTodoFile(
    { date: initialDate, todos: initialTodos, scheduled: [], archives: initialArchives, dailyNote: initialDailyNote, activeTodoId: null },
    1,
    async (change) => {
      if (change.archives) archiveWrites += 1;
      return { revision: ++revisionSeq, conflicts: [], data: null };
    },
  );

  const react = {
    useState(init) {
      const idx = cursor++;
      if (!(idx in slots)) slots[idx] = typeof init === "function" ? init() : init;
      return [slots[idx], (next) => {
        const updated = typeof next === "function" ? next(slots[idx]) : next;
        if (!Object.is(updated, slots[idx])) { slots[idx] = updated; dirty = true; }
      }];
    },
    useRef(init) {
      const idx = cursor++;
      if (!(idx in slots)) slots[idx] = { current: init };
      return slots[idx];
    },
    useMemo(factory, deps) {
      const idx = cursor++;
      const prev = slots[idx];
      if (!prev || !deps || deps.some((d, i) => !Object.is(d, prev.deps[i]))) slots[idx] = { deps, val: factory() };
      return slots[idx].val;
    },
    useCallback(fn, deps) { return react.useMemo(() => fn, deps); },
    useEffect(effect, deps) {
      const idx = cursor++;
      const prev = slots[idx];
      if (!prev || !deps || deps.some((d, i) => !Object.is(d, prev.deps[i]))) {
        pending.push(() => { prev?.cleanup?.(); slots[idx] = { deps, cleanup: effect() }; });
      }
    },
  };

  const apiMock = {
    async saveTodoMarkdown(directory, date, content) {
      savedMarkdown.push({ directory, date, content });
      return { filePath: `${directory}/${date}.md` };
    },
    async getDefaultTodoSaveDirectory() { return ""; },
    async getLegacyTodoSaveDirectory() { return ""; },
  };
  const visibilityMock = {
    visibilityInterval(fn) {
      visibilityTick = fn;
      return () => { if (visibilityTick === fn) visibilityTick = null; };
    },
  };

  const moduleCache = new Map();
  function loadTsModule(absPath) {
    if (SHARED_MODULES.has(absPath)) return SHARED_MODULES.get(absPath);
    if (moduleCache.has(absPath)) return moduleCache.get(absPath).exports;
    const record = { exports: {} };
    moduleCache.set(absPath, record);
    const code = ts.transpileModule(readFileSync(absPath, "utf8"), {
      fileName: "module.ts",
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    }).outputText;
    const dir = path.dirname(absPath);
    const localRequire = (request) => {
      if (request === "react") return react;
      if (path.resolve(dir, request).startsWith(path.join(TODOS_DIR, "api"))) return apiMock;
      if (request.endsWith("useVisibilityInterval") || request.endsWith("useVisibilityInterval.ts")) return visibilityMock;
      if (request.startsWith(".")) return loadTsModule(resolveTsPath(dir, request));
      throw new Error(`Unexpected import ${request} in ${absPath}`);
    };
    runInNewContext(code, { exports: record.exports, module: record, require: localRequire, Date: FakeDate, window: win, console });
    return record.exports;
  }

  const { useTodoArchives } = loadTsModule(path.join(TODOS_DIR, "useTodoArchives.ts"));
  const { useTodoSaving } = loadTsModule(path.join(TODOS_DIR, "useTodoSaving.ts"));
  const { useTodoRollover } = loadTsModule(path.join(TODOS_DIR, "useTodoRollover.ts"));

  let latest;
  function render() {
    for (let guard = 0; guard < 15; guard += 1) {
      dirty = false;
      cursor = 0;
      pending = [];
      const archiveHook = useTodoArchives(prefs.archiveRetentionDays);
      const savingHook = useTodoSaving({
        currentTodoDate: currentDate, todos, dailyNote, prefs,
        upsertArchive: archiveHook.upsertArchive,
        refreshArchive: archiveHook.refreshArchive,
        onMissingSaveDirectory: () => {},
      });
      useTodoRollover({
        currentTodoDate: currentDate,
        dayStartHour: prefs.dayStartHour,
        markdownOptions: savingHook.markdownOptions,
        noteTemplate: prefs.noteTemplate,
        todos, dailyNote, carryOverIncompleteTodos: true,
        saveDirectory: savingHook.saveDirectory,
        saveTodosToDisk: savingHook.saveTodosToDisk,
        upsertArchive: archiveHook.upsertArchive,
        refreshArchive: archiveHook.refreshArchive,
        onStartDay: (nextDate, carried) => { todos = carried; dailyNote = prefs.noteTemplate; currentDate = nextDate; dirty = true; },
      });
      latest = { ...archiveHook, ...savingHook };
      const effects = pending;
      pending = [];
      effects.forEach((fn) => fn());
      if (!dirty) break;
    }
    return latest;
  }

  async function flushAsync() {
    await new Promise((resolve) => setImmediate(resolve));
    await new Promise((resolve) => setImmediate(resolve));
    if (dirty) render();
  }

  async function advanceBy(ms) {
    const target = now + ms;
    while (true) {
      const due = [...timers.entries()].filter(([, t]) => t.at <= target).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      timers.delete(due[0]);
      now = due[1].at;
      due[1].cb();
      await flushAsync();
    }
    now = target;
    await flushAsync();
  }

  render();

  return {
    get state() { return latest; },
    get currentDate() { return currentDate; },
    get todos() { return todos; },
    get savedMarkdown() { return savedMarkdown; },
    get archiveWrites() { return archiveWrites; },
    setTodos(nextTodos) { todos = nextTodos; render(); },
    setPrefs(patch) { prefs = todoPrefsModule.normalizeTodoPrefs({ ...prefs, ...patch }); render(); },
    syncArchives(nextArchives) {
      todoStoreModule.adoptTodoFileData({ ...todoStoreModule.todoFileData(), archives: nextArchives }, ++revisionSeq, ["archives"]);
      render();
    },
    async triggerRolloverAt(isoDate) {
      now = new Date(`${isoDate}T08:00:00`).getTime();
      visibilityTick?.();
      await flushAsync();
    },
    advanceBy,
    flushAsync,
    cleanup() {
      slots.forEach((s) => s?.cleanup?.());
      if (prevWindow) Object.defineProperty(globalThis, "window", prevWindow);
      else delete globalThis.window;
    },
  };
}

test("auto-save refreshes today's archive on non-markdown field edits without rewriting Markdown or looping", async () => {
  const harness = createTodoHooksHarness({ initialDate: "2026-12-07", saveDirectory: "/notes" });
  try {
    const baseTodo = { id: "t1", title: "写周报", completed: false, createdAt: 100 };
    harness.setTodos([baseTodo]);
    await harness.advanceBy(750);
    assert.equal(harness.savedMarkdown.length, 1);
    assert.equal(harness.savedMarkdown[0].content, "- [ ] 写周报");
    assert.equal(harness.state.archives[0].savedToDisk, true);
    assert.equal(harness.state.archives[0].filePath, "/notes/2026-12-07.md");

    harness.setPrefs({ markdownNote: false, markdownPriority: false, markdownElapsed: false });
    await harness.flushAsync();
    const writesBeforeNonMdEdits = harness.archiveWrites;

    harness.setTodos([{
      ...baseTodo, priority: "high", color: "red",
      recurrence: { kind: "weekly", weekdays: [1, 5], remaining: 4 },
      focusMinutes: 35, focusedAt: 200, note: "只进归档不进导出",
    }]);
    await harness.advanceBy(800);

    assert.equal(harness.savedMarkdown.length, 1);
    const updated = harness.state.archives.find((entry) => entry.date === "2026-12-07");
    assert.equal(updated.savedToDisk, true);
    assert.equal(updated.filePath, "/notes/2026-12-07.md");
    assert.equal(updated.todos[0].priority, "high");
    assert.equal(updated.todos[0].color, "red");
    assert.deepEqual(structuredClone(updated.todos[0].recurrence), { kind: "weekly", weekdays: [1, 5], remaining: 4 });
    assert.equal(updated.todos[0].focusMinutes, 35);
    assert.equal(updated.todos[0].note, "只进归档不进导出");

    const writesAfterRefresh = harness.archiveWrites;
    assert.equal(writesAfterRefresh, writesBeforeNonMdEdits + 1);
    harness.setTodos([{ ...updated.todos[0], startedAt: 9999 }]);
    await harness.advanceBy(800);
    assert.equal(harness.archiveWrites, writesAfterRefresh);
  } finally {
    harness.cleanup();
  }
});

test("rollover refreshes today's archive when signature matches lastSavedSignature and preserves historical archives", async () => {
  const harness = createTodoHooksHarness({
    initialDate: "2026-12-07",
    initialTodos: [{ id: "t1", title: "复盘发布", completed: false, createdAt: 100 }],
    saveDirectory: "/notes",
  });
  try {
    await harness.state.saveTodayTodos();
    await harness.flushAsync();
    assert.equal(harness.savedMarkdown.length, 1);

    const staleArchive = structuredClone(harness.state.archives);
    harness.setTodos([{
      id: "t1", title: "复盘发布", completed: false, createdAt: 100,
      color: "green", recurrence: { kind: "daily", interval: 2 }, focusMinutes: 20,
    }]);
    await harness.flushAsync();
    harness.syncArchives(staleArchive);

    await harness.triggerRolloverAt("2026-12-08");
    assert.equal(harness.currentDate, "2026-12-08");
    assert.equal(harness.savedMarkdown.filter((entry) => entry.date === "2026-12-07").length, 1);
    const day1Archive = harness.state.archives.find((entry) => entry.date === "2026-12-07");
    assert.equal(day1Archive.savedToDisk, true);
    assert.equal(day1Archive.filePath, "/notes/2026-12-07.md");
    assert.equal(day1Archive.todos[0].color, "green");
    assert.deepEqual(structuredClone(day1Archive.todos[0].recurrence), { kind: "daily", interval: 2 });
    assert.equal(day1Archive.todos[0].focusMinutes, 20);

    harness.setTodos([{ ...harness.todos[0], color: "purple" }]);
    await harness.advanceBy(800);
    assert.equal(harness.state.archives.find((entry) => entry.date === "2026-12-07").todos[0].color, "green");
  } finally {
    harness.cleanup();
  }
});

test("synced unsaved archives keep existing same-id entries while merging unique local todos on rollover", async () => {
  const harness = createTodoHooksHarness({
    initialDate: "2026-12-07",
    initialTodos: [
      { id: "dup", title: "本机旧状态", completed: false, createdAt: 10, color: "blue" },
      { id: "a-only", title: "本机独有", completed: true, createdAt: 11, color: "orange" },
    ],
  });
  try {
    harness.syncArchives([{
      date: "2026-12-07",
      todos: [
        { id: "b-only", title: "另一台设备独有", completed: true, createdAt: 9 },
        { id: "dup", title: "另一台设备已完成", completed: true, createdAt: 10 },
      ],
      dailyNote: "B 的总结",
      savedAt: 500,
      savedToDisk: false,
    }]);

    await harness.triggerRolloverAt("2026-12-08");
    const merged = harness.state.archives.find((entry) => entry.date === "2026-12-07");
    assert.deepEqual(
      Array.from(merged.todos, (todo) => [todo.entityId ?? todo.id, todo.title, todo.completed, todo.color]),
      [
        ["b-only", "另一台设备独有", true, undefined],
        ["dup", "另一台设备已完成", true, undefined],
        ["a-only", "本机独有", true, "orange"],
      ],
    );
    assert.equal(merged.dailyNote, "B 的总结");
  } finally {
    harness.cleanup();
  }
});
