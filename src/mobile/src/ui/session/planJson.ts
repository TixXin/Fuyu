export const PLAN_INPUT_MAX = 8192;
const TRUNCATED_TAIL = "...[truncated]";

export type PlanRecord = Record<string, unknown>;

function plain(value: unknown): PlanRecord | null {
  return value && typeof value === "object" && !Array.isArray(value) ? (value as PlanRecord) : null;
}

function parseOnce(text: string): unknown {
  if (text.length > PLAN_INPUT_MAX || text.trimEnd().endsWith(TRUNCATED_TAIL)) return undefined;
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

export function parsePlanInput(input: string | undefined): PlanRecord | null {
  if (typeof input !== "string") return null;
  const first = parseOnce(input);
  if (typeof first === "string") return plain(parseOnce(first));
  return plain(first);
}

export function listOf(value: unknown): unknown[] | null {
  if (Array.isArray(value)) return value;
  if (typeof value === "string") {
    const parsed = parseOnce(value);
    return Array.isArray(parsed) ? parsed : null;
  }
  return null;
}

export function idOf(value: unknown): string | null {
  if (typeof value === "string" && value.trim() && value.length <= 64) return value.trim();
  if (typeof value === "number" && Number.isSafeInteger(value) && value >= 0) return String(value);
  return null;
}
