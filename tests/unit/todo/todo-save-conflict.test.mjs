import assert from "node:assert/strict";
import test from "node:test";
import {
  queueTodoChange,
  receiveTodoFileChange,
  subscribeTodoFile,
  switchToTodoFile,
  takeTodoStoreNotice,
  todoFileData,
} from "../../../src/desktop/ui/features/todos/todoStore.ts";
import { MAX_TODO_SUBTASKS } from "../../../src/desktop/ui/features/todos/normalize.ts";

Object.defineProperty(globalThis, "window", {
  configurable: true,
  value: { crypto: globalThis.crypto, setTimeout: globalThis.setTimeout },
});

const todo = (id, fields = {}) => ({ id, title: id, completed: false, createdAt: 1, ...fields });
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

function openFile(todos, scheduled = []) {
  const file = {
    revision: 1,
    changed: {},
    data: { date: "2026-12-23", todos, scheduled, archives: [], dailyNote: "", activeTodoId: null },
  };
  const writes = [];
  switchToTodoFile(file.data, 1, async ({ baseRevision, fieldRevisions = {}, ...change }) => {
    writes.push(change);
    const conflicts = Object.keys(change).filter((key) => (file.changed[key] ?? 0) > Math.min(baseRevision, fieldRevisions[key] ?? baseRevision));
    const kept = { ...change };
    for (const key of conflicts) delete kept[key];
    if (Object.keys(kept).length > 0) {
      file.data = { ...file.data, ...kept };
      file.revision += 1;
      for (const key of ["todos", "scheduled"]) if (key in kept) file.changed[key] = file.revision;
    }
    return { revision: file.revision, conflicts, data: conflicts.length > 0 ? file.data : null };
  });
  return {
    file,
    writes,
    elsewhere: (change) => {
      file.data = { ...file.data, ...change };
      file.revision += 1;
      for (const key of Object.keys(change)) file.changed[key] = file.revision;
      const { data, revision } = file;
      return () => receiveTodoFileChange(data, revision, Object.keys(change));
    },
  };
}

const notices = () => {
  const all = [];
  for (let notice = takeTodoStoreNotice(); notice; notice = takeTodoStoreNotice()) all.push(notice);
  return all;
};

test("a save that meets a change from elsewhere keeps both sides, in the file and on screen", async () => {
  const { file, writes, elsewhere } = openFile([todo("milk"), todo("bread"), todo("tea")]);
  const seen = [];
  const stop = subscribeTodoFile((data) => seen.push(data.todos));
  const announce = elsewhere({ todos: [todo("milk", { completed: true }), todo("bread"), todo("tea"), todo("phone")] });
  queueTodoChange({ todos: [todo("milk", { note: "两盒，低脂" }), todo("bread"), todo("tea"), todo("typed here")] });
  await settle();
  announce();
  await settle();

  assert.deepEqual(file.data.todos.map((item) => item.id).sort(), ["bread", "milk", "phone", "tea", "typed here"]);
  assert.deepEqual(file.data.todos.find((item) => item.id === "milk"), todo("milk", { note: "两盒，低脂", completed: true }));
  assert.deepEqual(todoFileData().todos, file.data.todos);
  assert.deepEqual(seen.at(-1), file.data.todos);
  assert.equal(writes.length, 2, "one refused save and one that puts both sides in");
  assert.deepEqual(notices(), []);
  stop();
});

test("the change from elsewhere is announced while the save is still on its way: still both sides, and it stops saving", async () => {
  const { file, writes, elsewhere } = openFile([todo("milk", { note: "两盒" })]);
  queueTodoChange({ todos: [todo("milk", { note: "两盒，低脂" })] });
  elsewhere({ todos: [todo("milk", { note: "三盒" })] })();
  queueTodoChange({ todos: [todo("milk", { note: "两盒，低脂，周五" })] });
  for (let turn = 0; turn < 20; turn += 1) await settle();

  assert.match(file.data.todos[0].note, /两盒，低脂，周五/);
  assert.match(file.data.todos[0].note, /三盒/);
  assert.deepEqual(todoFileData().todos, file.data.todos);
  assert.ok(writes.length <= 4, `it keeps saving over and over (${writes.length})`);
});

test("both sides renamed the same todo: the title typed here wins and the other one is in the note", async () => {
  const { file, elsewhere } = openFile([todo("milk")]);
  elsewhere({ todos: [todo("milk", { title: "买燕麦奶" })] });
  queueTodoChange({ todos: [todo("milk", { title: "买酸奶" })] });
  await settle();
  assert.deepEqual(file.data.todos, [todo("milk", { title: "买酸奶", note: "买燕麦奶" })]);
});

test("deleting here and deleting elsewhere both hold, but a todo edited elsewhere is not deleted with its new text", async () => {
  const { file, elsewhere } = openFile([todo("a"), todo("b"), todo("c"), todo("d")]);
  elsewhere({ todos: [todo("a"), todo("c", { note: "刚写的" }), todo("d")] });
  queueTodoChange({ todos: [todo("b"), todo("d")] });
  await settle();
  assert.deepEqual(file.data.todos, [todo("c", { note: "刚写的" }), todo("d")]);
  assert.deepEqual(notices(), []);
});

test("text typed into a todo that is gone by the time it is saved is shown in a notice", async () => {
  const { file, elsewhere } = openFile([todo("milk", { title: "买牛奶", note: "两盒" }), todo("bread")]);
  elsewhere({ todos: [todo("bread")] });
  queueTodoChange({ todos: [todo("milk", { title: "买牛奶", note: "两盒，低脂" }), todo("bread", { completed: true })] });
  await settle();
  assert.deepEqual(file.data.todos, [todo("bread", { completed: true })]);
  assert.deepEqual(notices(), [{ kind: "todoGone", title: "买牛奶", lost: "两盒，低脂" }]);
});

test("notes that do not fit together after a refused save: what is left out is shown in a notice", async () => {
  const mine = "甲".repeat(990);
  const { file, elsewhere } = openFile([todo("milk", { title: "买牛奶", note: "两盒" })]);
  elsewhere({ todos: [todo("milk", { title: "买牛奶", note: "去楼下超市买三盒低脂牛奶" })] });
  queueTodoChange({ todos: [todo("milk", { title: "买牛奶", note: mine })] });
  await settle();
  const [notice] = notices();
  const saved = file.data.todos[0].note;
  assert.equal([...saved].length, 1000);
  assert.equal(`${saved.slice(0, -1)}${notice.lost}`, `${mine} · 去楼下超市买三盒低脂牛奶`);
  assert.deepEqual([notice.kind, notice.title], ["noteFull", "买牛奶"]);
});

test("subtasks from both sides are kept, up to the number a todo can hold", async () => {
  const sub = (id) => ({ id, title: id, completed: false });
  const { file, elsewhere } = openFile([todo("milk", { subtasks: [sub("s0")] })]);
  elsewhere({ todos: [todo("milk", { subtasks: [{ ...sub("s0"), completed: true }, ...Array.from({ length: MAX_TODO_SUBTASKS - 2 }, (_, at) => sub(`e${at}`))] })] });
  queueTodoChange({ todos: [todo("milk", { subtasks: [sub("s0"), sub("m1"), sub("m2")] })] });
  await settle();
  const saved = file.data.todos[0].subtasks;
  const [notice] = notices();
  assert.equal(saved.length, MAX_TODO_SUBTASKS);
  assert.equal(saved.find((item) => item.id === "s0").completed, true);
  assert.equal(new Set([...saved.map((item) => item.title), notice.lost]).size, MAX_TODO_SUBTASKS + 1);
});

const later = (id, fields = {}) => todo(id, { date: "2026-12-24", ...fields });

for (const heard of [true, false]) {
  test(`a todo moved to a later day while both lists change elsewhere is not lost (${heard ? "heard before" : "not heard until after"} the save returns)`, async () => {
    const { file, writes, elsewhere } = openFile([todo("move me"), todo("repeat")]);
    const announce = elsewhere({ todos: [todo("move me"), todo("repeat", { completed: true })], scheduled: [later("next repeat")] });
    queueTodoChange({ todos: [todo("repeat")] });
    queueTodoChange({ scheduled: [later("move me")] });
    if (heard) announce();
    for (let turn = 0; turn < 20; turn += 1) await settle();
    if (!heard) announce();
    await settle();

    assert.deepEqual(file.data.todos, [todo("repeat", { completed: true })]);
    assert.deepEqual(file.data.scheduled.map((item) => item.id).sort(), ["move me", "next repeat"]);
    assert.deepEqual(todoFileData().todos, file.data.todos);
    assert.deepEqual(todoFileData().scheduled, file.data.scheduled);
    assert.ok(writes.length <= 5, `it keeps saving over and over (${writes.length})`);
    assert.deepEqual(notices(), []);
  });
}

test("two windows each move a todo to a later day: both are kept", async () => {
  const { file, elsewhere } = openFile([todo("a"), todo("b")]);
  elsewhere({ todos: [todo("b")], scheduled: [later("a")] });
  queueTodoChange({ todos: [todo("a")] });
  queueTodoChange({ scheduled: [later("b")] });
  for (let turn = 0; turn < 20; turn += 1) await settle();
  assert.deepEqual(file.data.todos, []);
  assert.deepEqual(file.data.scheduled.map((item) => item.id).sort(), ["a", "b"]);
});

test("saving something else first does not make this window's older todos overwrite the text just written elsewhere", async () => {
  const { file, elsewhere } = openFile([todo("milk"), todo("bread")]);
  const announce = elsewhere({ todos: [todo("milk", { note: "刚写的" }), todo("bread")] });
  queueTodoChange({ dailyNote: "今天的笔记" });
  await settle();
  queueTodoChange({ todos: [todo("milk"), todo("bread", { completed: true })] });
  await settle();
  announce();
  await settle();
  assert.deepEqual(file.data.todos, [todo("milk", { note: "刚写的" }), todo("bread", { completed: true })]);
  assert.equal(file.data.dailyNote, "今天的笔记");
  assert.deepEqual(todoFileData().todos, file.data.todos);
});

test("images from both sides that do not fit together are listed in the notice", async () => {
  const images = (side, count) => Array.from({ length: count }, (_, at) => `/kept/${side}-${at}-${"x".repeat(80)}.png`);
  const note = (paths) => paths.map((path) => `![截图](<${path}>)`).join(" ");
  const [mine, theirs] = [images("mine", 7), images("theirs", 7)];
  const { file, elsewhere } = openFile([todo("milk", { title: "买牛奶" })]);
  elsewhere({ todos: [todo("milk", { title: "买牛奶", note: note(theirs) })] });
  queueTodoChange({ todos: [todo("milk", { title: "买牛奶", note: note(mine) })] });
  await settle();
  const [notice] = notices();
  assert.deepEqual([notice.kind, notice.title, notice.lost], ["noteFull", "买牛奶", ""]);
  const kept = [...mine, ...theirs].filter((path) => file.data.todos[0].note.includes(path));
  assert.ok(notice.images.length > 0);
  assert.deepEqual([...kept, ...notice.images].sort(), [...mine, ...theirs].sort());
});
