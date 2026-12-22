const originOf = (key: string) => key.split(":")[0].trim();

export function matchMonitorKey(preferred: string | null | undefined, connected: readonly string[]): string | null {
  if (!preferred) return null;
  if (connected.includes(preferred)) return preferred;
  const sameOrigin = connected.filter((key) => originOf(key) === originOf(preferred));
  return sameOrigin.length === 1 ? sameOrigin[0] : null;
}
