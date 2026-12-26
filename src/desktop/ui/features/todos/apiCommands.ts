import { readProject } from "../../lib/todo-projects/prefix.ts";
import { MAX_FOCUS_CREDIT_MINUTES, addTodoFocusMinutes } from "./normalize.ts";
import { isDateString, isTodoExternalId, isTodoSource, sortScheduledTodos, todoItemToScheduled, toTodoItems } from "./schedule.ts";
import { daysBetween, listDay, noteOfDay } from "./todoHistory.ts";
import type { ScheduledTodo, TodoArchive, TodoItem } from "./types";

export type TodoApiResult =
  | { ok: true; data: unknown }
  | { ok: false; status: 400 | 404; error: string };

export type TodoApiState = {
  date: string;
  todos: TodoItem[];
  scheduledTodos: ScheduledTodo[];
  activeTodoId: string | null;
  dailyNote: string;
  archives: TodoArchive[];
};

export type TodoApiChange = {
  todos?: TodoItem[];
  scheduledTodos?: ScheduledTodo[];
  dailyNote?: string;
  schedule?: { title: string; date: string; project?: string; note?: string; deadline?: string; source?: string; externalId?: string };
  completed?: TodoItem;
};

export type TodoApiOutcome = { result: TodoApiResult; change?: TodoApiChange };

export const TODO_API_METHODS = [
  "todos.list", "todos.get", "todos.days", "todos.add", "todos.update", "todos.remove", "note.get", "note.set",
] as const;
export type TodoApiMethod = (typeof TODO_API_METHODS)[number];

const MAX_TITLE_LENGTH = 500;
const MAX_NOTE_LENGTH = 1000;
const DATE_PATTERN = /^\d{4}-\d{2}-\d{2}$/;

const ok = (data: unknown): TodoApiResult => ({ ok: true, data });
const fail = (status: 400 | 404, error: string): TodoApiOutcome => ({
  result: { ok: false, status, error },
});

function withLine(note: string, line: string): string {
  if (!line) return note;
  if (!note.trim()) return line;
  return note.endsWith("\n") ? `${note}${line}` : `${note}\n${line}`;
}

function asRecord(params: unknown): Record<string, unknown> {
  return params && typeof params === "object" && !Array.isArray(params)
    ? (params as Record<string, unknown>)
    : {};
}

function readTitle(value: unknown): string | null {
  if (typeof value !== "string") {
    return null;
  }
  const title = value.trim();
  return title && title.length <= MAX_TITLE_LENGTH ? title : null;
}

function readSource(value: unknown): { ok: true; value?: string } | { ok: false; outcome: TodoApiOutcome } {
  if (value === undefined || value === null) return { ok: true };
  if (isTodoSource(value)) return { ok: true, value };
  return { ok: false, outcome: fail(400, `"source" must be 1 to 32 lowercase letters, digits, or '-'.`) };
}

function readExternalId(value: unknown): { ok: true; value?: string } | { ok: false; outcome: TodoApiOutcome } {
  if (value === undefined || value === null) return { ok: true };
  if (isTodoExternalId(value)) return { ok: true, value };
  return { ok: false, outcome: fail(400, `"externalId" must be 1 to 128 non-whitespace characters.`) };
}

function readExternalRef(input: Record<string, unknown>): { ok: true; ref?: { source: string; externalId: string } } | { ok: false; outcome: TodoApiOutcome } {
  const source = readSource(input.source);
  if (!source.ok) return source;
  const externalId = readExternalId(input.externalId);
  if (!externalId.ok) return externalId;
  if (source.value && externalId.value) return { ok: true, ref: { source: source.value, externalId: externalId.value } };
  if (!source.value && !externalId.value) return { ok: true };
  return { ok: false, outcome: fail(400, `"source" and "externalId" must be provided together.`) };
}

function readTargetDate(value: unknown, minDate: string): { ok: true; value?: string } | { ok: false; outcome: TodoApiOutcome } {
  if (value === undefined) return { ok: true };
  if (typeof value !== "string" || !DATE_PATTERN.test(value) || !isDateString(value)) {
    return { ok: false, outcome: fail(400, `"date" must look like YYYY-MM-DD.`) };
  }
  if (value < minDate) {
    return { ok: false, outcome: fail(400, `"date" cannot be before the list's day (${minDate}).`) };
  }
  return { ok: true, value };
}

function filterListData(data: unknown, source?: string, externalId?: string): unknown {
  if (!source || !data || typeof data !== "object" || Array.isArray(data)) return data;
  const record = { ...(data as Record<string, unknown>) };
  const keep = (item: unknown) => {
    if (!item || typeof item !== "object") return false;
    const entry = item as { source?: unknown; externalId?: unknown };
    return entry.source === source && (externalId === undefined || entry.externalId === externalId);
  };
  if (Array.isArray(record.todos)) record.todos = record.todos.filter(keep);
  if (Array.isArray(record.scheduled)) record.scheduled = record.scheduled.filter(keep);
  return record;
}

function readFocusMinutes(value: unknown): { ok: true; value?: number } | { ok: false; outcome: TodoApiOutcome } {
  if (value === undefined) return { ok: true };
  if (typeof value === "number" && Number.isInteger(value) && value >= 1 && value <= MAX_FOCUS_CREDIT_MINUTES) {
    return { ok: true, value };
  }
  return { ok: false, outcome: fail(400, `"addFocusMinutes" must be a whole number from 1 to ${MAX_FOCUS_CREDIT_MINUTES}.`) };
}

function readCompleted(value: unknown): { ok: true; value?: boolean } | { ok: false; outcome: TodoApiOutcome } {
  if (value === undefined) return { ok: true };
  if (typeof value === "boolean") return { ok: true, value };
  return { ok: false, outcome: fail(400, `"completed" must be true or false.`) };
}

function applyCommonFields<T extends { title: string; project?: string; note?: string; deadline?: string }>(
  target: T,
  input: Record<string, unknown>,
): { ok: true; value: T } | { ok: false; outcome: TodoApiOutcome } {
  const next = { ...target };
  if ("title" in input) {
    const title = readTitle(input.title);
    if (!title) return { ok: false, outcome: fail(400, `"title" must be a non-empty string of at most ${MAX_TITLE_LENGTH} characters.`) };
    next.title = title;
  }
  if (input.project !== undefined) {
    if (input.project !== null && typeof input.project !== "string") {
      return { ok: false, outcome: fail(400, `"project" must be a string.`) };
    }
    const project = readProject(input.project);
    if (project) next.project = project;
    else delete next.project;
  }
  if (input.note !== undefined) {
    if (input.note !== null && (typeof input.note !== "string" || [...input.note].length > MAX_NOTE_LENGTH)) {
      return { ok: false, outcome: fail(400, `"note" must be a string of at most ${MAX_NOTE_LENGTH} characters.`) };
    }
    const note = typeof input.note === "string" && input.note.trim() ? input.note : undefined;
    if (note) next.note = note;
    else delete next.note;
  }
  if (input.deadline !== undefined) {
    if (input.deadline === null || input.deadline === "") {
      delete next.deadline;
    } else if (isDateString(input.deadline)) {
      next.deadline = input.deadline;
    } else {
      return { ok: false, outcome: fail(400, `"deadline" must look like YYYY-MM-DD.`) };
    }
  }
  return { ok: true, value: next };
}

function updateTodo(input: Record<string, unknown>, state: TodoApiState, now: number): TodoApiOutcome {
  const targetDate = "date" in input ? readTargetDate(input.date, state.date) : { ok: true as const, value: undefined };
  if (!targetDate.ok) return targetDate.outcome;

  const todayTarget = state.todos.find((todo) => todo.id === input.id);
  if (todayTarget) {
    const common = applyCommonFields(todayTarget, input);
    if (!common.ok) return common.outcome;
    let next = common.value;
    const completed = "completed" in input ? readCompleted(input.completed) : { ok: true as const, value: undefined };
    if (!completed.ok) return completed.outcome;
    const focus = "addFocusMinutes" in input ? readFocusMinutes(input.addFocusMinutes) : { ok: true as const, value: undefined };
    if (!focus.ok) return focus.outcome;
    if (targetDate.value && targetDate.value > state.date) {
      if (completed.value === true || (!("completed" in input) && next.completed)) {
        return fail(400, "A completed todo cannot be moved to a later date.");
      }
      if (focus.value !== undefined) {
        return fail(400, "Focus minutes can only be added to a todo on today's list.");
      }
      const scheduled = todoItemToScheduled(next, targetDate.value);
      return {
        result: ok(scheduled),
        change: {
          todos: state.todos.filter((todo) => todo.id !== next.id),
          scheduledTodos: sortScheduledTodos([...state.scheduledTodos, scheduled]),
        },
      };
    }
    if (completed.value !== undefined) {
      next.completed = completed.value;
      if (next.completed) delete next.startedAt;
    }
    if (focus.value !== undefined) next = addTodoFocusMinutes(next, focus.value, now);
    return {
      result: ok(next),
      change: {
        todos: state.todos.map((todo) => (todo.id === next.id ? next : todo)),
        ...(next.completed && !todayTarget.completed ? { completed: next } : {}),
      },
    };
  }

  const scheduledTarget = state.scheduledTodos.find((todo) => todo.id === input.id);
  if (scheduledTarget) {
    const common = applyCommonFields(scheduledTarget, input);
    if (!common.ok) return common.outcome;
    const nextScheduled = common.value;
    if (targetDate.value === state.date) {
      let todo = toTodoItems([nextScheduled])[0];
      const completed = "completed" in input ? readCompleted(input.completed) : { ok: true as const, value: undefined };
      if (!completed.ok) return completed.outcome;
      if (completed.value !== undefined) todo.completed = completed.value;
      const focus = "addFocusMinutes" in input ? readFocusMinutes(input.addFocusMinutes) : { ok: true as const, value: undefined };
      if (!focus.ok) return focus.outcome;
      if (focus.value !== undefined) todo = addTodoFocusMinutes(todo, focus.value, now);
      return {
        result: ok(todo),
        change: {
          todos: [todo, ...state.todos],
          scheduledTodos: state.scheduledTodos.filter((item) => item.id !== scheduledTarget.id),
          ...(todo.completed ? { completed: todo } : {}),
        },
      };
    }
    if ("completed" in input) {
      return fail(400, `Scheduled todos cannot be marked completed directly; set "date" to today first or delete it.`);
    }
    if ("addFocusMinutes" in input) {
      return fail(400, "Focus minutes can only be added to a todo on today's list.");
    }
    if (targetDate.value) nextScheduled.date = targetDate.value;
    return {
      result: ok(nextScheduled),
      change: {
        scheduledTodos: sortScheduledTodos(state.scheduledTodos.map((item) => (item.id === nextScheduled.id ? nextScheduled : item))),
      },
    };
  }

  return fail(404, "Todo not found.");
}

export function runTodoApiCall(
  method: TodoApiMethod,
  params: unknown,
  state: TodoApiState,
  create: { id: string; now: number },
): TodoApiOutcome {
  const input = asRecord(params);

  switch (method) {
    case "todos.days":
      return { result: daysBetween(input.from, input.to, state) };

    case "todos.list": {
      const source = readSource(input.source);
      if (!source.ok) return source.outcome;
      const externalId = readExternalId(input.externalId);
      if (!externalId.ok) return externalId.outcome;
      if (externalId.value && !source.value) return fail(400, `"externalId" requires "source".`);
      const day = listDay(input.date, state);
      if (day) {
        return { result: day.ok ? ok(filterListData(day.data, source.value, externalId.value)) : day };
      }
      return {
        result: ok(
          filterListData(
            {
              date: state.date,
              todos: state.todos,
              scheduled: state.scheduledTodos,
              activeTodoId: state.activeTodoId,
            },
            source.value,
            externalId.value,
          ),
        ),
      };
    }

    case "todos.get": {
      const found = state.todos.find((todo) => todo.id === input.id) ?? state.scheduledTodos.find((todo) => todo.id === input.id);
      return found ? { result: ok(found) } : fail(404, "Todo not found.");
    }

    case "todos.add": {
      const common = applyCommonFields<{ title: string; project?: string; note?: string; deadline?: string }>({ title: "" }, { ...input, title: input.title });
      if (!common.ok) return common.outcome;
      const { title, project, note, deadline } = common.value;
      const dateResult = readTargetDate(input.date, state.date);
      if (!dateResult.ok) return dateResult.outcome;
      const date = dateResult.value;
      const external = readExternalRef(input);
      if (!external.ok) return external.outcome;
      const ext = external.ref ? { source: external.ref.source, externalId: external.ref.externalId } : {};
      if (external.ref) {
        const existing =
          state.todos.find((todo) => todo.source === external.ref?.source && todo.externalId === external.ref?.externalId) ??
          state.scheduledTodos.find((todo) => todo.source === external.ref?.source && todo.externalId === external.ref?.externalId);
        if (existing) {
          const patch: Record<string, unknown> = { id: existing.id, title };
          for (const field of ["project", "note", "deadline", "date"]) {
            if (field in input) patch[field] = input[field];
          }
          return updateTodo(patch, state, create.now);
        }
      }
      if (typeof date === "string" && date > state.date) {
        return {
          result: ok({ title, date, ...(note ? { note } : {}), ...(deadline ? { deadline } : {}), ...ext, scheduled: true }),
          change: { schedule: { title, date, ...(project ? { project } : {}), ...(note ? { note } : {}), ...(deadline ? { deadline } : {}), ...ext } },
        };
      }
      const todo: TodoItem = {
        id: create.id, title, completed: false, createdAt: create.now,
        ...(project ? { project } : {}), ...(note ? { note } : {}), ...(deadline ? { deadline } : {}), ...ext,
      };
      return { result: ok(todo), change: { todos: [todo, ...state.todos] } };
    }

    case "todos.update":
      return updateTodo(input, state, create.now);

    case "todos.remove": {
      if (state.todos.some((todo) => todo.id === input.id)) {
        return {
          result: ok({ id: input.id }),
          change: { todos: state.todos.filter((todo) => todo.id !== input.id) },
        };
      }
      if (state.scheduledTodos.some((todo) => todo.id === input.id)) {
        return {
          result: ok({ id: input.id }),
          change: { scheduledTodos: state.scheduledTodos.filter((todo) => todo.id !== input.id) },
        };
      }
      return fail(404, "Todo not found.");
    }

    case "note.get":
      return { result: noteOfDay(input.date, state) ?? ok({ date: state.date, note: state.dailyNote }) };

    case "note.set": {
      const hasNote = typeof input.note === "string";
      const hasAppend = typeof input.append === "string";
      if (hasNote === hasAppend) {
        return fail(400, `Send either "note" (replace) or "append" (add a line), as a string.`);
      }
      const dailyNote = hasNote
        ? (input.note as string)
        : withLine(state.dailyNote, input.append as string);
      return { result: ok({ date: state.date, note: dailyNote }), change: { dailyNote } };
    }
  }
}
