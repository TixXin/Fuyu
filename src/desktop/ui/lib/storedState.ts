export function storedSinceRender<T>(current: T, atRender: T, load: () => T): T | null {
  if (current !== atRender) return null;
  const stored = load();
  return JSON.stringify(stored) === JSON.stringify(current) ? null : stored;
}
