const handlers = new WeakMap<object, () => void>();

export function withReminderComplete<T extends object>(reminder: T, onComplete?: () => void): T {
  if (onComplete) handlers.set(reminder, onComplete);
  return reminder;
}

export function getReminderComplete(reminder: unknown): (() => void) | undefined {
  return typeof reminder === "object" && reminder !== null ? handlers.get(reminder) : undefined;
}
