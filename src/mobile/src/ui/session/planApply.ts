import { taskIdFromResult } from "./planParseTasks.ts";
import { isFinished, PLAN_STEPS_MAX, type PlanOp, type Progress, type Work } from "./planTypes.ts";

export type PlanState = {
  steps: Work[] | null;
  override: Progress | null;
  partial: boolean;
  uncertain: boolean;
  intro?: string;
  taskSeq: number;
};

export function emptyState(): PlanState {
  return { steps: null, override: null, partial: false, uncertain: false, taskSeq: 0 };
}

export function activeIndexes(steps: readonly Work[]): number[] {
  const out: number[] = [];
  steps.forEach((step, index) => {
    if (step.status === "active") out.push(index + 1);
  });
  return out;
}

export function allFinished(steps: readonly Work[]): boolean {
  return steps.length > 0 && steps.every((step) => isFinished(step.status));
}

function sameSet(a: readonly number[], b: readonly number[]): boolean {
  return a.length === b.length && a.every((value) => b.includes(value));
}

function reconcile(state: PlanState, steps: Work[], progress: Progress | null): void {
  if (!progress) return;
  const mismatch =
    (progress.total > 0 && progress.total !== steps.length) ||
    (progress.allDone ? !allFinished(steps) : !sameSet(progress.current, activeIndexes(steps)));
  state.override = mismatch ? progress : null;
  state.uncertain = mismatch;
}

function advance(steps: Work[]): Work[] {
  const next = steps.map((step) => (step.status === "active" ? { ...step, status: "done" as const } : step));
  const first = next.findIndex((step) => step.status === "todo");
  if (first >= 0) next[first] = { ...next[first], status: "active" };
  return next;
}

function mark(steps: Work[], done: readonly number[], start: number | null): Work[] {
  const next = steps.slice();
  for (const number of done) if (number >= 1 && number <= next.length) next[number - 1] = { ...next[number - 1], status: "done" };
  if (start !== null && start >= 1 && start <= next.length) next[start - 1] = { ...next[start - 1], status: "active" };
  return next;
}

function merge(steps: readonly Work[], incoming: readonly Work[]): Work[] {
  const next = steps.slice();
  for (const item of incoming) {
    const at = item.id ? next.findIndex((step) => step.id === item.id) : -1;
    if (at >= 0) next[at] = { ...next[at], ...item, content: item.content || next[at].content };
    else if (next.length < PLAN_STEPS_MAX) next.push(item);
  }
  return next;
}

export function applyOp(state: PlanState, op: PlanOp, progress: Progress | null, output: unknown): boolean {
  switch (op.kind) {
    case "replace":
      state.steps = op.steps.slice(0, PLAN_STEPS_MAX);
      state.override = null;
      state.partial = false;
      state.uncertain = false;
      state.intro = op.intro;
      return true;
    case "merge":
      state.uncertain = state.uncertain || state.steps === null;
      state.steps = merge(state.steps ?? [], op.steps);
      state.override = null;
      state.partial = false;
      return true;
    case "advance":
    case "mark": {
      if (!state.steps) {
        if (!progress || (progress.total === 0 && !progress.allDone)) return false;
        state.override = progress;
        state.partial = true;
        return true;
      }
      state.steps = op.kind === "advance" ? advance(state.steps) : mark(state.steps, op.done, op.start);
      reconcile(state, state.steps, progress);
      return true;
    }
    case "create": {
      if (state.steps && state.steps.length >= PLAN_STEPS_MAX) return false;
      state.taskSeq += 1;
      const id = taskIdFromResult(output) ?? String(state.taskSeq);
      state.steps = [...(state.steps ?? []), { ...op.step, id }];
      state.override = null;
      state.partial = false;
      return true;
    }
    case "update": {
      if (!state.steps) return false;
      const at = state.steps.findIndex((step) => step.id === op.id);
      if (at < 0) return false;
      if (op.status === "deleted") {
        state.steps = state.steps.filter((_, index) => index !== at);
        return true;
      }
      const next = state.steps.slice();
      const current = next[at];
      next[at] = { ...current, ...(op.status ? { status: op.status } : {}), ...(op.active ? { active: op.active } : {}), ...(op.content ? { content: op.content } : {}) };
      state.steps = next;
      return true;
    }
  }
}
