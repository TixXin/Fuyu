import { listOf, idOf, type PlanRecord } from "./planJson.ts";
import { cleanPlanText } from "./planText.ts";
import { mapStatus, PLAN_STEPS_MAX, type PlanOp, type Work } from "./planTypes.ts";

const LIST_KEYS = ["todos", "plan", "steps", "items"];
const TEXT_KEYS = ["content", "step", "title", "description", "subject", "text", "name"];

export function workOf(item: unknown): Work | null {
  if (typeof item === "string") return { content: cleanPlanText(item), status: "todo" };
  if (!item || typeof item !== "object" || Array.isArray(item)) return null;
  const record = item as PlanRecord;
  let content = "";
  for (const key of TEXT_KEYS) {
    content = cleanPlanText(record[key]);
    if (content) break;
  }
  const active = cleanPlanText(record.activeForm ?? record.active_form);
  const id = idOf(record.id);
  return { ...(id ? { id } : {}), content, ...(active ? { active } : {}), status: mapStatus(record.status) };
}

export function workList(value: unknown): Work[] | null {
  const list = listOf(value);
  if (!list) return null;
  const out: Work[] = [];
  for (const item of list.slice(0, PLAN_STEPS_MAX)) {
    const work = workOf(item);
    if (work) out.push(work);
  }
  return out;
}

export function parseWhole(record: PlanRecord): PlanOp | null {
  for (const key of LIST_KEYS) {
    if (record[key] === undefined) continue;
    const steps = workList(record[key]);
    if (steps) return { kind: "replace", steps };
  }
  return null;
}
