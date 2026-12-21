export function sameRecord<T extends Record<string, unknown>>(a: T, b: T): boolean {
  const keysA = Object.keys(a);
  const keysB = Object.keys(b);
  return (
    keysA.length === keysB.length &&
    keysA.every((key) => Object.prototype.hasOwnProperty.call(b, key) && Object.is(a[key], b[key]))
  );
}

export function sameArray<T>(a: readonly T[], b: readonly T[], eq: (x: T, y: T) => boolean = Object.is): boolean {
  return a.length === b.length && a.every((item, index) => eq(item, b[index]));
}

export function sameSet<T>(a: ReadonlySet<T>, b: ReadonlySet<T>): boolean {
  if (a.size !== b.size) return false;
  for (const item of a) if (!b.has(item)) return false;
  return true;
}

export function sameMap<K, V extends Record<string, unknown>>(a: ReadonlyMap<K, V>, b: ReadonlyMap<K, V>): boolean {
  if (a.size !== b.size) return false;
  for (const [key, value] of a) {
    const other = b.get(key);
    if (!other || !sameRecord(value, other)) return false;
  }
  return true;
}

export function statusRank(item: { state: string; priority?: number }): number {
  if (typeof item.priority === "number" && Number.isFinite(item.priority)) return item.priority;
  if (item.state === "attention" || item.state === "waiting") return 85;
  if (item.state === "running") return 80;
  return 5;
}
