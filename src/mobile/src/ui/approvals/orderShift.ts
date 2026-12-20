export function orderShifted(previous: readonly string[] | null, next: readonly string[]): boolean {
  if (!previous || previous.length === 0) return false;
  const before = new Map<string, number>();
  previous.forEach((key, index) => before.set(key, index));
  return next.some((key, index) => {
    const was = before.get(key);
    return was !== undefined && was !== index;
  });
}

export type ShiftSnapshot = { keys: readonly string[]; extra: string };

export function shiftTrigger(previous: ShiftSnapshot | null, next: ShiftSnapshot): boolean {
  if (!previous) return false;
  return previous.extra !== next.extra || orderShifted(previous.keys, next.keys);
}

export function protectedSnapshot(keys: readonly string[], asking: ReadonlySet<string>, extra: string): ShiftSnapshot {
  let last = -1;
  keys.forEach((key, index) => {
    if (asking.has(key)) last = index;
  });
  return last < 0 ? { keys: [], extra: "" } : { keys: keys.slice(0, last + 1), extra };
}
