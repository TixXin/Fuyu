import { escapeHidden } from "./editsPath.ts";

export const PLAN_TEXT_MAX = 200;
const RAW_MAX = 1200;

export function cleanPlanText(raw: unknown): string {
  if (typeof raw !== "string") return "";
  const bounded = raw.length > RAW_MAX ? raw.slice(0, RAW_MAX) : raw;
  const folded = bounded.replace(/\s+/g, " ").trim();
  if (!folded) return "";
  const points = Array.from(folded);
  const clipped = points.length > PLAN_TEXT_MAX ? `${points.slice(0, PLAN_TEXT_MAX).join("").trimEnd()}…` : folded;
  return escapeHidden(clipped);
}
