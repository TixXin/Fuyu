import { idOf, type PlanRecord } from "./planJson.ts";
import { cleanPlanText } from "./planText.ts";
import { mapStatus, type PlanOp } from "./planTypes.ts";

export function parseTaskCreate(record: PlanRecord): PlanOp | null {
  const content = cleanPlanText(record.subject ?? record.title ?? record.description);
  if (!content) return null;
  const active = cleanPlanText(record.activeForm ?? record.active_form);
  return { kind: "create", step: { content, ...(active ? { active } : {}), status: "todo" } };
}

export function parseTaskUpdate(record: PlanRecord): PlanOp | null {
  const id = idOf(record.taskId ?? record.id ?? record.task_id);
  if (!id) return null;
  const raw = typeof record.status === "string" ? record.status.trim().toLowerCase() : "";
  const status = raw === "deleted" ? "deleted" : raw ? mapStatus(raw) : null;
  const active = cleanPlanText(record.activeForm ?? record.active_form);
  const content = cleanPlanText(record.subject);
  return { kind: "update", id, status, ...(active ? { active } : {}), ...(content ? { content } : {}) };
}

export function taskIdFromResult(output: unknown): string | null {
  if (typeof output !== "string") return null;
  const found = /#\s*(\d{1,9})\b/.exec(output.slice(0, 300));
  return found ? found[1] : null;
}
