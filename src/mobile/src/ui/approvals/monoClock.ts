export function monoNow(): number {
  const clock = (globalThis as { performance?: { now?: () => number } }).performance;
  return typeof clock?.now === "function" ? clock.now() : Date.now();
}
