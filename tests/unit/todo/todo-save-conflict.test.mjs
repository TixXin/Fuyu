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

function openFile(todos) {
  const file = {
    revision: 1,
    todosRevision: 1,
    data: { date: "2026-12-23", todos, scheduled: [], archives: [], dailyNote: "", activeTodoId: null },
  };
  const writes = [];
  switchToTodoFile(file.data, 1, async ({ baseRevision, ...change }) => {
    writes.push(change);
    const conflicts = change.todos && file.todosRevision > baseRevision ? ["todos"] : [];
    const kept = { ...change };
    for (const key of conflicts) delete kept[key];
    if (Object.keys(kept).length > 0) {
      file.data = { ...file.data, ...kept };
      file.revision += 1;
    }
    return { revision: file.revision, conflicts, data: conflicts.length > 0 ? file.data : null };
  });
  return {
    file,
    writes,
    elsewhere: (change) => {
      file.data = { ...file.data, ...change };
      file.revision += 1;
      file.todosRevision = file.revision;
      return () => receiveTodoFileChange(file.data, file.revision, Object.keys(change));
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
