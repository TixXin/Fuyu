import { shiftDate } from "../todoDays.ts";
import { demoError, localDay, type DemoFixtures, type DemoTodo } from "./types.ts";

export type DemoTodosController = {
  list: (params: Record<string, unknown>) => unknown;
  add: (params: Record<string, unknown>) => DemoTodo;
  update: (params: Record<string, unknown>) => DemoTodo;
  remove: (params: Record<string, unknown>) => { ok: true };
  reset: (fixtures: DemoFixtures) => void;
};

export function createDemoTodos(initial: DemoFixtures, now: () => number, onChange: () => void): DemoTodosController {
  let todayKey = localDay(now());
  let nextTodoId = 100;
  let byDay = buildMap(todayKey, initial);

  function buildMap(day: string, fixtures: DemoFixtures): Map<string, DemoTodo[]> {
    const map = new Map<string, DemoTodo[]>();
    map.set(day, fixtures.todosToday.map((item) => ({ ...item })));
    map.set(shiftDate(day, 1), fixtures.todosTomorrow.map((item) => ({ ...item })));
    map.set(shiftDate(day, -1), fixtures.todosYesterday.map((item) => ({ ...item })));
    return map;
  }

  return {
    list(params) {
      const date = typeof params.date === "string" && params.date ? params.date : todayKey;
      if (date < todayKey) {
        const past = byDay.get(date);
        if (!past) throw demoError("NOT_FOUND");
        return { date, todos: past.map((item) => ({ ...item })), activeTodoId: null };
      }
      if (date > todayKey) {
        const planned = byDay.get(date) ?? [];
        return { date, todos: [], scheduled: planned.map((item) => ({ ...item })), activeTodoId: null };
      }
      const today = byDay.get(todayKey) ?? [];
      return { date: todayKey, todos: today.map((item) => ({ ...item })), activeTodoId: today.find((item) => !item.completed)?.id ?? null };
    },
    add(params) {
      const title = typeof params.title === "string" ? params.title.trim() : "";
      if (!title) throw demoError("BAD_PAYLOAD");
      const date = typeof params.date === "string" && params.date ? params.date : todayKey;
      const todo: DemoTodo = { id: `demo-t-${nextTodoId++}`, title, completed: false, createdAt: now() };
      const list = byDay.get(date) ?? [];
      list.push(todo);
      byDay.set(date, list);
      onChange();
      return { ...todo };
    },
    update(params) {
      const id = typeof params.id === "string" ? params.id : "";
      for (const list of byDay.values()) {
        const found = list.find((item) => item.id === id);
        if (!found) continue;
        if (typeof params.title === "string" && params.title.trim()) found.title = params.title.trim();
        if (typeof params.completed === "boolean") found.completed = params.completed;
        onChange();
        return { ...found };
      }
      throw demoError("NOT_FOUND");
    },
    remove(params) {
      const id = typeof params.id === "string" ? params.id : "";
      for (const [key, list] of byDay.entries()) {
        const next = list.filter((item) => item.id !== id);
        if (next.length !== list.length) {
          byDay.set(key, next);
          onChange();
          return { ok: true };
        }
      }
      return { ok: true };
    },
    reset(fixtures) {
      todayKey = localDay(now());
      byDay = buildMap(todayKey, fixtures);
    },
  };
}
