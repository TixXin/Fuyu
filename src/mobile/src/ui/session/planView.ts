import type { SessionPlan } from "./planDerive.ts";
import { PLAN_ROWS_SHOWN, type PlanStatus } from "./planTypes.ts";

export type PlanMode = "running" | "stopped" | "done";
export type PlanRow = { text: string; status: PlanStatus };

export type PlanView = {
  mode: PlanMode;
  known: boolean;
  position: number;
  total: number;
  done: number;
  currentText: string | null;
  moreActive: number;
  rows: PlanRow[];
  hiddenRows: number;
  intro?: string;
  uncertain: boolean;
  partial: boolean;
};

export function planView(plan: SessionPlan | null, working: boolean): PlanView | null {
  if (!plan || plan.total <= 0) return null;
  const latest = plan.turn === plan.turns;
  let mode: PlanMode;
  if (plan.allDone) {
    if (!latest) return null;
    mode = "done";
  } else if (latest) {
    mode = working ? "running" : "stopped";
  } else if (working) {
    mode = "running";
  } else {
    return null;
  }
  const steps = plan.steps;
  const active = steps ? steps.filter((step) => step.status === "active") : [];
  const rows = steps ? steps.slice(0, PLAN_ROWS_SHOWN) : [];
  return {
    mode,
    known: steps !== null,
    position: plan.position,
    total: plan.total,
    done: plan.done,
    currentText: active[0]?.text || null,
    moreActive: Math.max(0, active.length - 1),
    rows,
    hiddenRows: steps ? Math.max(0, steps.length - rows.length) : 0,
    ...(plan.intro ? { intro: plan.intro } : {}),
    uncertain: plan.uncertain,
    partial: plan.partial,
  };
}
