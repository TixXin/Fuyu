const LEADING_TIME = /^\s*(\d{1,2})[:：](\d{2})(?:\s*[-~～–—]\s*(\d{1,2})[:：](\d{2}))?\s+(.+)$/u;

export type ParsedTodoLeadingTime = {
  hours: number;
  minutes: number;
  timeKey: string;
  label: string;
};

export function parseLeadingTodoTime(title: string): ParsedTodoLeadingTime | null {
  const match = LEADING_TIME.exec(title);
  if (!match) return null;
  const hours = Number(match[1]);
  const minutes = Number(match[2]);
  if (!Number.isInteger(hours) || !Number.isInteger(minutes) || hours < 0 || hours > 23 || minutes < 0 || minutes > 59) {
    return null;
  }
  const label = match[5].trim();
  if (!label) return null;
  const timeKey = `${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}`;
  return { hours, minutes, timeKey, label };
}

const CLOCK_TIME = /^\s*(\d{1,2})[:：](\d{2})\s*$/u;

export function normalizeTodoTime(value: string): string | null {
  const match = CLOCK_TIME.exec(value);
  if (!match) return null;
  const hours = Number(match[1]);
  const minutes = Number(match[2]);
  if (hours > 23 || minutes > 59) return null;
  return `${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}`;
}

export function withLeadingTodoTime(title: string, time: string | undefined): string {
  const label = parseLeadingTodoTime(title)?.label ?? title.trim();
  if (time === undefined) return label;
  const normalized = normalizeTodoTime(time);
  return normalized ? `${normalized} ${label}` : title;
}

export function resolveTodoTime(todo: { title: string; timeOfDay?: string | null }): ParsedTodoLeadingTime | null {
  if (typeof todo.timeOfDay === "string") {
    const normalized = normalizeTodoTime(todo.timeOfDay);
    if (normalized) {
      const [hours, minutes] = normalized.split(":").map(Number);
      const parsedTitle = parseLeadingTodoTime(todo.title);
      const label = parsedTitle?.label ?? todo.title.trim();
      if (label) {
        return { hours, minutes, timeKey: normalized, label };
      }
    }
  }
  return parseLeadingTodoTime(todo.title);
}
