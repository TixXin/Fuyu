export function hostAway(error: unknown): boolean {
  const code = (error as { code?: unknown } | null)?.code;
  return code === "not-ready" || code === "peer-gone";
}
