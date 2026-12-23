import type { AppliedTodosChange, RolloverTodosRequest, RolloverTodosResult, TodosChange, TodosData } from "./api";
import type { TodoEditLoss } from "./editMerge.ts";
import { sortScheduledTodos } from "./schedule.ts";
import { keepUndeleted, mergeTodoLists, type TodoLists } from "./todoListMerge.ts";
import type { TodoItem } from "./types";

type Writer = (change: TodosChange) => Promise<AppliedTodosChange>;
type RolloverWriter = (request: RolloverTodosRequest) => Promise<RolloverTodosResult>;
type Listener = (data: Readonly<TodosData>, changed: ReadonlySet<keyof TodosData>) => void;
type CompletionListener = (todo: TodoItem) => void;
type Field = keyof TodosData;
type Held = { revision: number; next: TodosData };
export type TodoStoreNotice =
  | { kind: "migrationFailed" | "reimported" | "startedEmpty"; keptFile?: string }
  | { kind: "restoredBackup"; backupAt?: number; keptFile?: string }
  | { kind: "restoredOld"; oldDate: string | null; keptFile?: string }
  | TodoEditLoss;

const RETRY_MS = 2000;
const LISTS = ["todos", "scheduled"] as const;

let data: TodosData | null = null;
let revision = 0;
let writer: Writer | null = null;
let rolloverWriter: RolloverWriter | null = null;
let pending: TodosChange = {};
let hasPending = false;
let inflight: TodosChange = {};
let loadedRevision = 0;
let fieldRevisions: Partial<Record<Field, number>> = {};
let held: Partial<Record<Field, Held>> = {};
let writing = false;
let flushPromise: Promise<void> | null = null;
let saved: TodoLists = { todos: [], scheduled: [] };
const movedHere = new Map<string, number>();
let notices: readonly TodoStoreNotice[] = [];
const noticeListeners = new Set<() => void>();
const listeners = new Set<Listener>();
const completionListeners = new Set<CompletionListener>();

export function switchToTodoFile(
  initial: TodosData,
  initialRevision: number,
  write: Writer,
  rollover?: RolloverWriter,
) {
  data = { ...initial };
  saved = { todos: initial.todos, scheduled: initial.scheduled };
  movedHere.clear();
  revision = initialRevision;
  loadedRevision = initialRevision;
  fieldRevisions = {};
  held = {};
  inflight = {};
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

function changeNotices(next: readonly TodoStoreNotice[]) {
  notices = next;
  for (const listener of noticeListeners) listener();
}

export function setTodoStoreNotice(next: TodoStoreNotice) {
  changeNotices([...notices, next]);
}

export function currentTodoStoreNotice(): TodoStoreNotice | null {
  return notices[0] ?? null;
}

export function todoNoticeImages(): string[] {
  return notices.flatMap((notice) => ("lost" in notice ? notice.images ?? [] : []));
}

export function takeTodoStoreNotice() {
  const current = currentTodoStoreNotice();
  if (current) changeNotices(notices.slice(1));
  return current;
}

export function subscribeTodoStoreNotice(listener: () => void) {
  noticeListeners.add(listener);
  return () => {
    noticeListeners.delete(listener);
  };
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

function knownRevision(key: Field) {
  return fieldRevisions[key] ?? loadedRevision;
}

function noteRevision(key: Field, at: number) {
  fieldRevisions[key] = Math.max(knownRevision(key), at);
}

function isLocal(key: Field) {
  return key in pending || key in inflight;
}

export function adoptTodoFileData(
  next: TodosData,
  nextRevision: number,
  fields: readonly (keyof TodosData)[],
  completedIds: readonly string[] = [],
) {
  adopt(next, nextRevision, fields, completedIds);
}

export function receiveTodoFileChange(
  next: TodosData,
  nextRevision: number,
  fields: readonly (keyof TodosData)[],
  completedIds: readonly string[] = [],
) {
  if (!data) return;
  for (const [id, savedAt] of movedHere) if (savedAt < nextRevision) movedHere.delete(id);
  const fresh = fields.filter((key) => key in next && nextRevision > knownRevision(key));
  const free = fresh.filter((key) => !isLocal(key));
  for (const key of fresh) {
    if (isLocal(key) && nextRevision > (held[key]?.revision ?? 0)) held[key] = { revision: nextRevision, next };
  }
  adoptFromElsewhere(next, nextRevision, free, completedIds);
  if (hasPending) void flush();
}

function adoptHeld() {
  if (!data) return;
  for (const key of Object.keys(held) as Field[]) {
    const entry = held[key];
    if (!entry || isLocal(key)) continue;
    delete held[key];
    if (entry.revision > knownRevision(key)) adoptFromElsewhere(entry.next, entry.revision, [key], []);
  }
}

function writeBase() {
  let base = revision;
  for (const entry of Object.values(held)) if (entry) base = Math.min(base, entry.revision - 1);
  return base;
}

function olderLists(change: TodosChange, base: number): Pick<TodosChange, "fieldRevisions"> {
  const older = LISTS.filter((key) => key in change && knownRevision(key) < base);
  return older.length > 0 ? { fieldRevisions: Object.fromEntries(older.map((key) => [key, knownRevision(key)])) } : {};
}

function adoptFromElsewhere(
  next: TodosData,
  at: number,
  fields: readonly Field[],
  completedIds: readonly string[],
  merged: Partial<TodoLists> = {},
) {
  if (!data) return;
  const wanted = {
    todos: merged.todos ?? (fields.includes("todos") ? next.todos : data.todos),
    scheduled: merged.scheduled ?? (fields.includes("scheduled") ? next.scheduled : data.scheduled),
  };
  const lists = keepUndeleted(data, wanted, next, movedHere);
  const changed = LISTS.filter((key) => fields.includes(key) || lists[key] !== wanted[key]);
  const before = { saved, fieldRevisions: { ...fieldRevisions } };
  adopt({ ...next, ...lists }, at, [...new Set([...fields, ...changed])], completedIds);
  for (const key of changed) {
    const seen = fields.includes(key);
    saved = { ...saved, [key]: seen ? next[key] : before.saved[key] };
    if (!seen) fieldRevisions = { ...fieldRevisions, [key]: before.fieldRevisions[key] };
    if (seen && JSON.stringify(lists[key]) === JSON.stringify(next[key])) delete pending[key];
    else pending = { ...pending, [key]: lists[key] };
  }
  hasPending = Object.keys(pending).length > 0;
}

function adopt(
  next: TodosData,
  nextRevision: number,
  fields: readonly Field[],
  completedIds: readonly string[],
) {
  if (!data) return;
  revision = Math.max(revision, nextRevision);
  const changed = new Set<keyof TodosData>();
  let adopted: TodosData = data;
  for (const key of fields) {
    if (!(key in next)) continue;
    noteRevision(key, nextRevision);
    if (key === "todos" || key === "scheduled") saved = { ...saved, [key]: next[key] };
    if (JSON.stringify(next[key]) === JSON.stringify(adopted[key])) continue;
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
    if (key === "todos" || key === "scheduled") {
      const here = new Set((value as readonly { id: string }[]).map((item) => item.id));
      for (const { id } of data[key]) if (!here.has(id)) movedHere.set(id, Infinity);
    }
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

function keepBothSides(latest: TodosData, at: number, fields: readonly Field[]) {
  if (!data) return;
  const { todos, scheduled } = data;
  const ids = (list: readonly { id: string }[]) => new Set(list.map((item) => item.id));
  adoptFromElsewhere(latest, at, fields, [], {
    ...(fields.includes("todos") ? { todos: mergeTodoLists(saved.todos, todos, latest.todos, ids(scheduled), setTodoStoreNotice) } : {}),
    ...(fields.includes("scheduled")
      ? { scheduled: sortScheduledTodos(mergeTodoLists(saved.scheduled, scheduled, latest.scheduled, ids(todos), setTodoStoreNotice)) }
      : {}),
  });
}

function flush(): Promise<void> {
  if (writing || !hasPending || !writer) return flushPromise ?? Promise.resolve();
  writing = true;
  const run = (async () => {
    const change = pending;
    pending = {};
    hasPending = false;
    inflight = change;
    let applied: AppliedTodosChange;
    try {
      const base = writeBase();
      applied = await writer!({ ...change, baseRevision: base, ...olderLists(change, base) });
    } catch (error) {
      console.error("Failed to save the todos; trying again", error);
      pending = { ...change, ...pending };
      hasPending = true;
      inflight = {};
      writing = false;
      flushPromise = null;
      window.setTimeout(() => void flush(), RETRY_MS);
      return;
    }
    writing = false;
    flushPromise = null;
    inflight = {};
    for (const key of Object.keys(change) as Field[]) noteRevision(key, applied.revision);
    for (const key of applied.conflicts) if ((held[key]?.revision ?? Infinity) <= applied.revision) delete held[key];
    for (const key of LISTS) if (change[key] && !applied.conflicts.includes(key)) saved = { ...saved, [key]: change[key] };
    const derivedFields = (applied.updatedFields ?? []).filter((field) => !(field in pending));
    const fieldsToAdopt = [...applied.conflicts, ...derivedFields.filter((field) => !applied.conflicts.includes(field))];
    if (applied.data && LISTS.some((key) => applied.conflicts.includes(key))) keepBothSides(applied.data, applied.revision, fieldsToAdopt);
    else if (applied.data && fieldsToAdopt.length > 0) adoptTodoFileData(applied.data, applied.revision, fieldsToAdopt);
    else revision = Math.max(revision, applied.revision);
    adoptHeld();
    if (!LISTS.some(isLocal)) {
      for (const [id, savedAt] of movedHere) if (savedAt === Infinity) movedHere.set(id, applied.revision);
    }
    if (hasPending) void flush();
  })();
  flushPromise = run;
  return run;
}
