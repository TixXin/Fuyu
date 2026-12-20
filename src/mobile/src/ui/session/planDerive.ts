import type { Message } from "./MessageView.tsx";
import { activeIndexes, allFinished, applyOp, emptyState } from "./planApply.ts";
import { planOp } from "./planOps.ts";
import { parseDesktopResult } from "./planParseDesktop.ts";
import { isFinished, type PlanStep, type Work } from "./planTypes.ts";
import { startsTurn } from "./turnStart.ts";

export type SessionPlan = {
  source: string;
  steps: PlanStep[] | null;
  done: number;
  total: number;
  position: number;
  current: number[];
  allDone: boolean;
  partial: boolean;
  uncertain: boolean;
  intro?: string;
  turn: number;
  turns: number;
  lastSeq: number;
};

export function stepText(step: Work): string {
  return step.status === "active" && step.active ? step.active : step.content;
}

export function stepsSummary(steps: readonly Work[]): { done: number; total: number; position: number; current: number[]; allDone: boolean } {
  const done = steps.filter((step) => isFinished(step.status)).length;
  const allDone = allFinished(steps);
  const current = activeIndexes(steps);
  const open = steps.findIndex((step) => !isFinished(step.status));
  return { done, total: steps.length, position: allDone ? steps.length : current[0] ?? (open >= 0 ? open + 1 : steps.length), current, allDone };
}

export function derivePlan(messages: readonly Message[] | null): SessionPlan | null {
  if (!messages) return null;
  const state = emptyState();
  let turn = 0;
  let changedTurn = 0;
  let lastSeq = 0;
  let source = "";
  for (const message of messages) {
    if (startsTurn(message)) turn += 1;
    for (const block of message.blocks) {
      if (block.kind !== "tool") continue;
      const op = planOp(block.name, block.input);
      if (op === null || block.result?.isError) continue;
      if (op === "unreadable") {
        state.uncertain = true;
        continue;
      }
      const output = block.result?.output;
      const progress = /update_plan$/i.test(block.name) ? parseDesktopResult(output) : null;
      if (applyOp(state, op, progress, output)) {
        changedTurn = turn;
        lastSeq = message.seq;
        source = block.name.toLowerCase();
      }
    }
  }
  const base = { source, partial: state.partial, uncertain: state.uncertain, turn: changedTurn, turns: turn, lastSeq, ...(state.intro ? { intro: state.intro } : {}) };
  if (state.steps && state.steps.length > 0) {
    const summary = stepsSummary(state.steps);
    const steps = state.steps.map((step) => ({ text: stepText(step), status: step.status }));
    if (state.override) return { ...base, steps, ...fromProgress(state.override) };
    return { ...base, steps, ...summary };
  }
  if (state.override) return { ...base, steps: null, ...fromProgress(state.override) };
  return null;
}

function fromProgress(progress: { current: number[]; total: number; allDone: boolean }) {
  const first = progress.current[0] ?? 1;
  return {
    done: progress.allDone ? progress.total : Math.max(0, first - 1),
    total: progress.total,
    position: progress.allDone ? progress.total : first,
    current: progress.current,
    allDone: progress.allDone,
  };
}
