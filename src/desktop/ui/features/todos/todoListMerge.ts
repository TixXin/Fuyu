import { withoutStart } from "./activeTodos.ts";
import { addedImages, applyNoteEdit, applyTitleEdit, editLoss, typedNote, type TodoEditLoss } from "./editMerge.ts";
import { MAX_TODO_SUBTASKS } from "./normalize.ts";
import { sortScheduledTodos } from "./schedule.ts";
import type { ScheduledTodo, TodoItem, TodoSubtask } from "./types.ts";

export type TodoLists = { todos: TodoItem[]; scheduled: ScheduledTodo[] };

type Entry = { id: string };
type Listed = Pick<TodoItem, "id" | "title" | "note" | "subtasks"> & Partial<Pick<TodoItem, "completed" | "startedAt" | "activeSubtaskId">>;
type Tell = (loss: TodoEditLoss) => void;
type Rules<T> = {
  merge: (base: T | undefined, mine: T, latest: T) => T;
  editedElsewhere: (base: T, latest: T) => boolean;
  onGone: (base: T, mine: T) => void;
};

const LISTED = ["id", "title", "note", "subtasks", "updatedAt", "deviceId"];
const JOINER = " · ";
const same = (left: unknown, right: unknown) => JSON.stringify(left) === JSON.stringify(right);
const byId = <T extends Entry>(list: readonly T[]) => new Map(list.map((item) => [item.id, item]));

function sameOrder(left: readonly Entry[], right: readonly Entry[]): boolean {
  const inLeft = new Set(left.map((item) => item.id));
  const inRight = new Set(right.map((item) => item.id));
  return same(
    left.filter((item) => inRight.has(item.id)).map((item) => item.id),
    right.filter((item) => inLeft.has(item.id)).map((item) => item.id),
  );
}

function mergeEntries<T extends Entry>(base: readonly T[], mine: readonly T[], latest: readonly T[], rules: Rules<T>): T[] {
  const before = byId(base);
  const here = byId(mine);
  const there = byId(latest);
  const kept = new Map<string, T>();
  for (const item of mine) {
    const from = before.get(item.id);
    const other = there.get(item.id);
    if (other) kept.set(item.id, rules.merge(from, item, other));
    else if (from) rules.onGone(from, item);
    else kept.set(item.id, item);
  }
  for (const item of latest) {
    const from = before.get(item.id);
    if (!here.has(item.id) && (!from || rules.editedElsewhere(from, item))) kept.set(item.id, item);
  }
  const [first, second] = sameOrder(base, latest) ? [mine, latest] : [latest, mine];
  const order = first.filter((item) => kept.has(item.id)).map((item) => item.id);
  const placed = new Set(order);
  let after = -1;
  for (const { id } of second) {
    if (!kept.has(id)) continue;
    if (placed.has(id)) {
      after = order.indexOf(id);
      continue;
    }
    after += 1;
    order.splice(after, 0, id);
    placed.add(id);
  }
  return order.map((id) => kept.get(id)!);
}

function mergeSubtasks(base: readonly TodoSubtask[], mine: readonly TodoSubtask[], latest: readonly TodoSubtask[]): TodoSubtask[] {
  return mergeEntries(base, mine, latest, {
    merge: (from, here, there) => ({
      ...there,
      title: here.title === from?.title ? there.title : here.title,
      completed: here.completed === from?.completed ? there.completed : here.completed,
    }),
    editedElsewhere: (from, there) => from.title !== there.title,
    onGone: () => undefined,
  });
}

function mergeFields<T extends Listed>(base: T, mine: T, latest: T): T {
  const before = base as Record<string, unknown>;
  const here = mine as Record<string, unknown>;
  const merged: Record<string, unknown> = { ...latest };
  for (const key of new Set([...Object.keys(before), ...Object.keys(here)])) {
    if (LISTED.includes(key) || same(before[key], here[key])) continue;
    if (here[key] === undefined) delete merged[key];
    else merged[key] = here[key];
  }
  return merged as T;
}

function mergeTodo<T extends Listed>(base: T, mine: T, latest: T, tell: Tell): T {
  let merged = mergeFields(base, mine, latest);
  const lost: string[] = [];
  const images: string[] = [];
  if (!same(base.subtasks, mine.subtasks)) {
    const subtasks = mergeSubtasks(base.subtasks ?? [], mine.subtasks ?? [], latest.subtasks ?? []);
    lost.push(...subtasks.slice(MAX_TODO_SUBTASKS).map((subtask) => subtask.title));
    merged = { ...merged, subtasks: subtasks.slice(0, MAX_TODO_SUBTASKS) };
    if (subtasks.length === 0) delete merged.subtasks;
  }
  if (base.note !== mine.note) {
    const edit = applyNoteEdit(merged, mine.note ?? "", base.note ?? "");
    merged = edit.todo;
    lost.push(edit.lost);
    images.push(...edit.images);
  }
  const edit = applyTitleEdit(merged, mine.title, base.title);
  lost.push(edit.lost);
  const loss = editLoss("noteFull", edit.todo.title, lost.filter(Boolean).join(JOINER), images);
  if (loss) tell(loss);
  if (edit.todo.completed) return withoutStart(edit.todo);
  const active = edit.todo.activeSubtaskId;
  if (!active || edit.todo.subtasks?.some((subtask) => subtask.id === active && !subtask.completed)) return edit.todo;
  const next = { ...edit.todo };
  delete next.activeSubtaskId;
  return next;
}

function typedText(from: Listed, todo: Listed): string {
  const known = byId(from.subtasks ?? []);
  return [
    todo.title === from.title ? "" : todo.title,
    typedNote(from.note ?? "", todo.note ?? ""),
    ...(todo.subtasks ?? []).filter((subtask) => known.get(subtask.id)?.title !== subtask.title).map((subtask) => subtask.title),
  ].filter(Boolean).join(JOINER);
}

export function mergeTodoLists<T extends Listed>(
  base: readonly T[],
  mine: readonly T[],
  latest: readonly T[],
  movedHere: ReadonlySet<string>,
  tell: Tell,
): T[] {
  const goneLoss = (from: T, todo: T) =>
    editLoss("todoGone", from.title, typedText(from, todo), addedImages(from.note ?? "", todo.note ?? ""));
  const tellGone = (from: T, todo: T) => {
    const loss = goneLoss(from, todo);
    if (loss) tell(loss);
  };
  return mergeEntries(base, mine, latest, {
    merge: (from, here, there) => mergeTodo(from ?? there, here, there, tell),
    editedElsewhere: (from, there) => {
      if (!goneLoss(from, there)) return false;
      if (!movedHere.has(there.id)) return true;
      tellGone(from, there);
      return false;
    },
    onGone: tellGone,
  });
}

export function keepUndeleted(before: TodoLists, after: TodoLists, file: TodoLists, movedHere: ReadonlyMap<string, number>): TodoLists {
  const kept = new Set([...after.todos, ...after.scheduled].map((item) => item.id));
  const missing = new Set([...before.todos, ...before.scheduled].map((item) => item.id).filter((id) => !kept.has(id)));
  if (missing.size === 0) return after;
  let { todos, scheduled } = after;
  for (const id of missing) {
    const wanted = (item: { id: string }) => item.id === id;
    const inFile = file.todos.some(wanted) || file.scheduled.some(wanted);
    if (!inFile && !movedHere.has(id)) continue;
    const from = inFile ? file : before;
    const today = from.todos.find(wanted);
    const later = from.scheduled.find(wanted);
    if (today) todos = [...todos, today];
    else if (later) scheduled = sortScheduledTodos([...scheduled, later]);
  }
  return { todos, scheduled };
}
