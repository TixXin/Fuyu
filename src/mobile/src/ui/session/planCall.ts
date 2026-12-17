import { stepsSummary } from "./planDerive.ts";
import { planOp } from "./planOps.ts";
import { parseDesktopResult } from "./planParseDesktop.ts";

export function planCallProgress(name: string, input: string | undefined, output: string | undefined): string | null {
  const op = planOp(name, input);
  if (!op || op === "unreadable") return null;
  if (op.kind === "replace" || op.kind === "merge") {
    if (op.steps.length === 0) return null;
    const summary = stepsSummary(op.steps);
    return `${summary.position}/${summary.total}`;
  }
  const progress = /update_plan$/i.test(name) ? parseDesktopResult(output) : null;
  if (!progress || progress.allDone || progress.total <= 0 || progress.current.length === 0) return null;
  return `${progress.current[0]}/${progress.total}`;
}
