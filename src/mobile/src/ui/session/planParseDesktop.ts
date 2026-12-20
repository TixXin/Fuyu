import type { PlanRecord } from "./planJson.ts";
import { parseWhole } from "./planParseWhole.ts";
import { cleanPlanText } from "./planText.ts";
import { PLAN_STEPS_MAX, type PlanOp, type Progress } from "./planTypes.ts";

function indexes(value: unknown): number[] | null {
  const list = Array.isArray(value) ? value : typeof value === "number" ? [value] : null;
  if (!list) return null;
  const out: number[] = [];
  for (const item of list.slice(0, PLAN_STEPS_MAX)) if (typeof item === "number" && Number.isInteger(item)) out.push(item);
  return out;
}

export function isDesktopShape(record: PlanRecord): boolean {
  return record.advance !== undefined || record.done !== undefined || record.start !== undefined || (Array.isArray(record.items) && record.plan === undefined);
}

export function parseDesktop(record: PlanRecord): PlanOp | null {
  if (record.items !== undefined) {
    const whole = parseWhole({ items: record.items });
    if (!whole || whole.kind !== "replace") return null;
    const intro = cleanPlanText(record.intro);
    return intro ? { ...whole, intro } : whole;
  }
  if (record.advance === true) return { kind: "advance" };
  const done = indexes(record.done);
  const start = typeof record.start === "number" && Number.isInteger(record.start) ? record.start : null;
  if (done === null && start === null) return null;
  return { kind: "mark", done: done ?? [], start };
}

const SINGLE = /step\s+(\d{1,4})\s+of\s+(\d{1,4})\b/i;
const MANY = /steps\s+((?:\d{1,4}\s*,\s*)*\d{1,4})\s+of\s+(\d{1,4})\b/i;
const EVERY = /every\s+step\s+is\s+done/i;
const SHOWN = /plan\s+shown\s*\(\s*(\d{1,4})\s+steps?\s*\)/i;

export function parseDesktopResult(output: unknown): Progress | null {
  if (typeof output !== "string") return null;
  const head = output.slice(0, 300);
  if (EVERY.test(head)) return { current: [], total: 0, allDone: true };
  const many = MANY.exec(head);
  if (many) return { current: many[1].split(",").map((part) => Number(part.trim())).filter((n) => n > 0), total: Number(many[2]), allDone: false };
  const single = SINGLE.exec(head);
  if (single) return { current: [Number(single[1])], total: Number(single[2]), allDone: false };
  const shown = SHOWN.exec(head);
  if (shown) return { current: [], total: Number(shown[1]), allDone: false };
  return null;
}
