import { parsePlanInput } from "./planJson.ts";
import { parseCursor } from "./planParseCursor.ts";
import { isDesktopShape, parseDesktop } from "./planParseDesktop.ts";
import { parseTaskCreate, parseTaskUpdate } from "./planParseTasks.ts";
import { parseWhole } from "./planParseWhole.ts";
import type { PlanRead } from "./planTypes.ts";

const WHOLE = new Set(["write_todos", "update_steps", "todo_write"]);

export function isPlanTool(name: string): boolean {
  const lower = name.toLowerCase();
  return WHOLE.has(lower) || lower === "todowrite" || lower === "update_plan" || lower === "mcp__ccd_turn__update_plan" || lower === "taskcreate" || lower === "taskupdate";
}

export function planOp(name: string, input: string | undefined): PlanRead {
  const lower = name.toLowerCase();
  if (!isPlanTool(lower)) return null;
  const record = parsePlanInput(input);
  if (!record) return "unreadable";
  let op;
  if (lower === "taskcreate") op = parseTaskCreate(record);
  else if (lower === "taskupdate") op = parseTaskUpdate(record);
  else if (lower === "todowrite") op = parseCursor(record);
  else if (lower === "mcp__ccd_turn__update_plan") op = parseDesktop(record);
  else if (lower === "update_plan") op = isDesktopShape(record) ? parseDesktop(record) : parseWhole(record);
  else op = parseWhole(record);
  return op ?? "unreadable";
}
