import assert from "node:assert/strict";
import test from "node:test";
import { formatTodosAsMarkdown, getTodoSignature } from "../../../src/desktop/ui/features/todos/markdown.ts";
import { parseScheduledTodos, parseTodoArchives, parseTodos } from "../../../src/desktop/ui/features/todos/normalize.ts";
import { toTodoItems } from "../../../src/desktop/ui/features/todos/schedule.ts";
import { hasTodoTags, readTags, todoTagHoverLines, withTags } from "../../../src/desktop/ui/features/todos/tags.ts";
import { dueReminderId, pickDueReminders } from "../../../src/desktop/ui/features/todos/dueReminders.ts";
import { en as todoEn, zhCN as todoZh } from "../../../src/desktop/ui/i18n/sections/todoIsland.ts";

test("old todos without priority or color read back unchanged", () => {
  const old = [{ id: "a", title: "写周报", completed: false, createdAt: 1 }];
  assert.deepEqual(parseTodos(JSON.stringify(old)), old);
  const scheduled = [{ id: "s", title: "牙医", date: "2026-11-20", createdAt: 2, project: "家" }];
  assert.deepEqual(parseScheduledTodos(JSON.stringify(scheduled)), scheduled);
  const archives = [{ date: "2026-11-01", todos: old, dailyNote: "", savedAt: 0, savedToDisk: true }];
  assert.deepEqual(parseTodoArchives(JSON.stringify(archives))[0].todos, old);
});

test("priority and color are kept when valid and dropped when not", () => {
  const [todo, odd] = parseTodos(JSON.stringify([
    { id: "a", title: "交报销", completed: false, createdAt: 1, priority: "high", color: "red" },
    { id: "b", title: "买菜", completed: false, createdAt: 2, priority: "urgent", color: "#ff0000" },
  ]));
  assert.equal(todo.priority, "high");
  assert.equal(todo.color, "red");
  assert.equal("priority" in odd, false);
  assert.equal("color" in odd, false);
  const [scheduled] = parseScheduledTodos(JSON.stringify([{ id: "s", title: "牙医", date: "2026-11-20", createdAt: 0, priority: "low", color: "blue" }]));
  assert.deepEqual(readTags(scheduled), { priority: "low", color: "blue" });
});

test("a scheduled todo keeps its tags when it becomes today's", () => {
  const [item] = toTodoItems([{ id: "s", title: "牙医", date: "2026-11-20", createdAt: 0, priority: "high", color: "green" }]);
  assert.deepEqual(item, { id: "s", title: "牙医", completed: false, createdAt: 0, priority: "high", color: "green" });
});

test("withTags sets one tag at a time and undefined clears it", () => {
  const todo = { id: "a", title: "x", priority: "high", color: "red" };
  assert.deepEqual(withTags(todo, { color: "blue" }), { id: "a", title: "x", priority: "high", color: "blue" });
  assert.deepEqual(withTags(todo, { priority: undefined }), { id: "a", title: "x", color: "red" });
  assert.deepEqual(withTags({ id: "b", title: "y" }, { priority: "nope" }), { id: "b", title: "y" });
});

test("the Markdown export and its signature do not change with tags", () => {
  const plain = [{ id: "a", title: "写周报", completed: true, createdAt: 0 }];
  const tagged = [{ ...plain[0], priority: "high", color: "red" }];
  assert.equal(formatTodosAsMarkdown(tagged), formatTodosAsMarkdown(plain));
  assert.equal(getTodoSignature("2026-11-15", tagged, ""), getTodoSignature("2026-11-15", plain, ""));
});

test("only high-priority due todos are reminded, each once a day", () => {
  const due = [
    { id: "a", title: "交报销", date: "2026-11-15", createdAt: 0, priority: "high" },
    { id: "b", title: "买菜", date: "2026-11-15", createdAt: 0, priority: "medium" },
    { id: "c", title: "牙医", date: "2026-11-14", createdAt: 0, priority: "high" },
    { id: "d", title: "看书", date: "2026-11-15", createdAt: 0 },
  ];
  const seen = new Set();
  assert.deepEqual(pickDueReminders(due, seen).map((todo) => todo.id), ["a", "c"]);
  assert.deepEqual(pickDueReminders(due, seen), []);
  assert.equal(dueReminderId(due[0]), "todo-due:2026-11-15:a");
  assert.deepEqual(pickDueReminders([{ ...due[0], date: "2026-11-22" }], seen).map((todo) => todo.id), ["a"]);
});

test("todoTagHoverLines returns empty when no tags are configured and lists only set fields in order", () => {
  assert.equal(hasTodoTags({}), false);
  assert.equal(hasTodoTags({ priority: "urgent", color: "#ff0000" }), false);
  assert.equal(hasTodoTags({ priority: "low" }), true);
  assert.equal(hasTodoTags({ color: "purple" }), true);
  assert.equal(hasTodoTags({ recurrence: { kind: "daily" } }), true);
  assert.deepEqual(todoTagHoverLines({ title: "买菜" }, todoZh.tags), []);
  assert.deepEqual(todoTagHoverLines({ title: "09:00 开会" }, todoZh.tags), []);
  assert.deepEqual(todoTagHoverLines({ title: "买菜", deadline: "2026-11-20" }, todoZh.tags), []);
  assert.deepEqual(todoTagHoverLines({ title: "09:00 开会", deadline: "2026-11-20" }, todoZh.tags), []);
  assert.deepEqual(
    todoTagHoverLines(
      { title: "09:30 季度复盘", priority: "high", color: "red", recurrence: { kind: "weekly" }, deadline: "2026-11-20" },
      todoZh.tags,
    ),
    [
      { text: "高优先级" },
      { text: "颜色：红色", color: "var(--todo-tag-red)" },
      { text: "每周重复" },
      { text: "时间：09:30" },
      { text: "截止日：2026-11-20" },
    ],
  );
  assert.deepEqual(
    todoTagHoverLines({ title: "交周报", color: "blue", recurrence: { kind: "workdays", interval: 2 } }, todoZh.tags),
    [{ text: "颜色：蓝色", color: "var(--todo-tag-blue)" }, { text: "每 2 个法定工作日重复" }],
  );
  assert.deepEqual(
    todoTagHoverLines(
      { title: "8:05 Sync roadmap", priority: "low", color: "green", recurrence: { kind: "lunarYearly", interval: 3 }, deadline: "2026-12-01" },
      todoEn.tags,
    ),
    [
      { text: "Low priority" },
      { text: "Color: Green", color: "var(--todo-tag-green)" },
      { text: "Repeat every 3 years (lunar)" },
      { text: "Time: 08:05" },
      { text: "Deadline: 2026-12-01" },
    ],
  );
  assert.deepEqual(
    todoTagHoverLines(
      { title: "16:00 周报", recurrence: { kind: "weekly", weekdays: [1, 5] } },
      todoZh.tags,
    ),
    [{ text: "每周一、五重复" }, { text: "时间：16:00" }],
  );
  assert.deepEqual(
    todoTagHoverLines(
      { title: "交房租", recurrence: { kind: "monthly", monthDay: 15 } },
      todoEn.tags,
    ),
    [{ text: "Repeat monthly on the 15th" }],
  );
  assert.deepEqual(
    todoTagHoverLines(
      { title: "09:00 域名续费", recurrence: { kind: "yearly", month: 11, monthDay: 19 } },
      todoZh.tags,
    ),
    [{ text: "每年 11 月 19 日重复" }, { text: "时间：09:00" }],
  );
  assert.deepEqual(
    todoTagHoverLines(
      { title: "09:00 Domain renewal", recurrence: { kind: "yearly", month: 11, monthDay: 19 } },
      todoEn.tags,
    ),
    [{ text: "Repeat yearly on Nov 19" }, { text: "Time: 09:00" }],
  );
});
