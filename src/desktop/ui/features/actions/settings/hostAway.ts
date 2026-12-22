const codeOf = (error: unknown) => (error as { code?: unknown } | null)?.code;

export function hostAway(error: unknown): boolean {
  const code = codeOf(error);
  return code === "not-ready" || code === "peer-gone";
}

export function stateUnreadable(error: unknown): boolean {
  return codeOf(error) === "state-unreadable";
}
