export function touchBoundedMap<K, V>(map: Map<K, V>, key: K): V | undefined {
  if (!map.has(key)) return undefined;
  const value = map.get(key) as V;
  map.delete(key);
  map.set(key, value);
  return value;
}

export function setBoundedMap<K, V>(
  map: Map<K, V>,
  key: K,
  value: V,
  limit: number,
  onEvict?: (evictedKey: K, evictedValue: V) => void,
): void {
  map.delete(key);
  map.set(key, value);
  while (map.size > limit) {
    const oldest = map.entries().next().value;
    if (!oldest) break;
    map.delete(oldest[0]);
    onEvict?.(oldest[0], oldest[1]);
  }
}

export function addBoundedSet<T>(set: Set<T>, value: T, limit: number): void {
  set.delete(value);
  set.add(value);
  while (set.size > limit) {
    const oldest = set.values().next().value;
    if (oldest === undefined) break;
    set.delete(oldest);
  }
}

export function pruneMapByKeys<K, V>(map: Map<K, V>, keep: ReadonlySet<K>, limit: number): void {
  if (map.size <= limit) return;
  for (const key of map.keys()) {
    if (map.size <= limit) break;
    if (!keep.has(key)) map.delete(key);
  }
  while (map.size > limit) {
    const oldest = map.keys().next().value;
    if (oldest === undefined) break;
    map.delete(oldest);
  }
}

export function pruneExpiredMap<K, V>(map: Map<K, V>, isExpired: (value: V) => boolean): void {
  for (const [key, value] of map) {
    if (isExpired(value)) map.delete(key);
  }
}
