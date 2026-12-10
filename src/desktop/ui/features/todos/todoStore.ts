import type { AppliedTodosChange, RolloverTodosRequest, RolloverTodosResult, TodosChange, TodosData } from "./api";
import type { TodoItem } from "./types";

type Writer = (change: TodosChange) => Promise<AppliedTodosChange>;
type RolloverWriter = (request: RolloverTodosRequest) => Promise<RolloverTodosResult>;
type Listener = (data: Readonly<TodosData>, changed: ReadonlySet<keyof TodosData>) => void;
type CompletionListener = (todo: TodoItem) => void;
export type TodoStoreNotice = "migrationFailed" | "reimported";

const RETRY_MS = 2000;

let data: TodosData | null = null;
let revision = 0;
let writer: Writer | null = null;
let rolloverWriter: RolloverWriter | null = null;
let pending: TodosChange = {};
let hasPending = false;
let writing = false;
let flushPromise: Promise<void> | null = null;
let notice: TodoStoreNotice | null = null;
const listeners = new Set<Listener>();
const completionListeners = new Set<CompletionListener>();

export function switchToTodoFile(
  initial: TodosData,
  initialRevision: number,
  write: Writer,
  rollover?: RolloverWriter,
) {
  data = { ...initial };
  revision = initialRevision;
  writer = write;
  rolloverWriter = rollover ?? null;
}

export function canRolloverTodoFile(): boolean {
  return data !== null && rolloverWriter !== null;
}

export function rolloverTodoFile(request: RolloverTodosRequest): Promise<RolloverTodosResult> | null {
  if (!data || !rolloverWriter) return null;
  return rolloverWriter(request);
}

export function todoFileData(): Readonly<TodosData> | null {
  return data;
}

export function setTodoStoreNotice(next: TodoStoreNotice) {
  notice = next;
}

export function takeTodoStoreNotice() {
  const current = notice;
  notice = null;
  return current;
}

export function subscribeTodoFile(listener: Listener) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function subscribeTodoCompletions(listener: CompletionListener) {
  completionListeners.add(listener);
  return () => {
    completionListeners.delete(listener);
  };
}

export function adoptTodoFileData(
  next: TodosData,
  nextRevision: number,
  fields: readonly (keyof TodosData)[],
  completedIds: readonly string[] = [],
) {
  if (!data) return;
  revision = Math.max(revision, nextRevision);
  const changed = new Set<keyof TodosData>();
  let adopted: TodosData = data;
  for (const key of fields) {
    if (!(key in next) || JSON.stringify(next[key]) === JSON.stringify(adopted[key])) continue;
    changed.add(key);
    adopted = { ...adopted, [key]: next[key] };
    delete pending[key];
  }
  data = adopted;
  hasPending = Object.keys(pending).length > 0;
  if (changed.size > 0) for (const listener of listeners) listener(adopted, changed);
  for (const id of completedIds) {
    const todo = adopted.todos.find((item) => item.id === id);
    if (todo?.completed) for (const listener of completionListeners) listener(todo);
  }
}

export function queueTodoChange(change: TodosChange) {
  if (!data) return;
  let changed = false;
  for (const key of Object.keys(change) as (keyof TodosData)[]) {
    const value = change[key];
    if (value === undefined || JSON.stringify(value) === JSON.stringify(data[key])) continue;
    data = { ...data, [key]: value };
    pending = { ...pending, [key]: value };
    changed = true;
  }
  if (!changed) return;
  hasPending = true;
  void flush();
}

export async function flushTodoChanges(): Promise<void> {
  for (let pass = 0; pass < 3; pass += 1) {
    if (flushPromise) {
      await flushPromise;
    } else if (hasPending && !writing) {
      await flush();
    } else {
      break;
    }
  }
}

function flush(): Promise<void> {
  if (writing || !hasPending || !writer) return flushPromise ?? Promise.resolve();
  writing = true;
  const run = (async () => {
    const change = pending;
    pending = {};
    hasPending = false;
    let applied: AppliedTodosChange;
    try {
      applied = await writer!({ ...change, baseRevision: revision });
    } catch (error) {
      console.error("Failed to save the todos; trying again", error);
      pending = { ...change, ...pending };
      hasPending = true;
      writing = false;
      flushPromise = null;
      window.setTimeout(() => void flush(), RETRY_MS);
      return;
    }
    writing = false;
    flushPromise = null;
    const derivedFields = (applied.updatedFields ?? []).filter((field) => !(field in pending));
    const fieldsToAdopt = [...applied.conflicts, ...derivedFields.filter((field) => !applied.conflicts.includes(field))];
    if (applied.data && fieldsToAdopt.length > 0) adoptTodoFileData(applied.data, applied.revision, fieldsToAdopt);
    else revision = Math.max(revision, applied.revision);
    if (hasPending) void flush();
  })();
  flushPromise = run;
  return run;
}
