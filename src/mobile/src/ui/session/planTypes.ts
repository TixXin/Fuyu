export const PLAN_STEPS_MAX = 200;
export const PLAN_ROWS_SHOWN = 50;

export type PlanStatus = "done" | "active" | "todo" | "failed" | "skipped" | "blocked";

export type PlanStep = { text: string; status: PlanStatus };

export type Work = { id?: string; content: string; active?: string; status: PlanStatus };

export type Progress = { current: number[]; total: number; allDone: boolean };

export type PlanOp =
  | { kind: "replace"; steps: Work[]; intro?: string }
  | { kind: "merge"; steps: Work[] }
  | { kind: "advance" }
  | { kind: "mark"; done: number[]; start: number | null }
  | { kind: "create"; step: Work }
  | { kind: "update"; id: string; status: PlanStatus | "deleted" | null; active?: string; content?: string };

export type PlanRead = PlanOp | "unreadable" | null;

export function mapStatus(raw: unknown): PlanStatus {
  if (typeof raw !== "string") return "todo";
  switch (raw.trim().toLowerCase()) {
    case "completed":
    case "complete":
    case "done":
      return "done";
    case "in_progress":
    case "in-progress":
    case "active":
      return "active";
    case "failed":
    case "error":
      return "failed";
    case "cancelled":
    case "canceled":
    case "skipped":
      return "skipped";
    case "blocked":
      return "blocked";
    default:
      return "todo";
  }
}

export function isFinished(status: PlanStatus): boolean {
  return status === "done" || status === "skipped";
}
