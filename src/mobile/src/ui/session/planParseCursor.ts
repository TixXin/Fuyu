import type { PlanRecord } from "./planJson.ts";
import { parseWhole, workList } from "./planParseWhole.ts";
import type { PlanOp } from "./planTypes.ts";

export function parseCursor(record: PlanRecord): PlanOp | null {
  if (record.merge !== true) return parseWhole(record);
  const steps = workList(record.todos);
  return steps ? { kind: "merge", steps } : null;
}
