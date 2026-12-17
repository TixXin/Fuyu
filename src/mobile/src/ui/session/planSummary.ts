import type { TextKey } from "../../i18n/zh.ts";
import type { PlanView } from "./planView.ts";
import type { PlanStatus } from "./planTypes.ts";

export type Translate = (key: TextKey, values?: Record<string, string | number>) => string;

export function planSummary(view: PlanView, t: Translate): string {
  const { position, total } = view;
  if (view.mode === "done") return t("planDone", { total });
  if (view.mode === "stopped") return t("planStopped", { position, total });
  if (view.known && view.currentText) {
    if (view.moreActive > 0) return t("planRunningMore", { position, total, step: view.currentText, count: view.moreActive });
    return t("planRunning", { position, total, step: view.currentText });
  }
  return t("planStep", { position, total });
}

const SPOKEN: Record<PlanStatus, TextKey> = {
  done: "planStatusDone",
  active: "planStatusActive",
  todo: "planStatusTodo",
  failed: "planStatusFailed",
  skipped: "planStatusSkipped",
  blocked: "planStatusBlocked",
};

export function spokenStep(status: PlanStatus, text: string, index: number, t: Translate): string {
  return t(SPOKEN[status], { text: text || t("planStepN", { n: index + 1 }) });
}
