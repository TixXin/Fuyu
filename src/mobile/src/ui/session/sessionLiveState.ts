export type SessionLiveSource = {
  title?: string | null;
  light?: string | null;
  cwd?: string | null;
  remoteHost?: string | null;
  turnStartedAt?: number;
  lastReply?: string | null;
  failureReason?: string | null;
};

export type SessionLive = {
  title: string | null;
  light: string | null;
  working: boolean;
  turnStartedAt?: number;
  cwd: string | null;
  remoteHost: string | null;
  lastReply: string | null;
  failureReason?: string | null;
};

export function resolveSessionLive(input: {
  online: boolean;
  liveEntry: SessionLiveSource | null | undefined;
  cachedEntry: SessionLiveSource | null | undefined;
  fallbackLight: string | undefined;
}): SessionLive {
  const entry = input.liveEntry ?? input.cachedEntry ?? null;
  const rawLight = entry?.light ?? input.fallbackLight ?? null;
  const working = input.online && rawLight === "working";
  const light = !input.online && rawLight === "working" ? null : rawLight;
  return {
    title: entry?.title?.trim() || null,
    light,
    working,
    cwd: entry?.cwd ?? null,
    remoteHost: entry?.remoteHost ?? null,
    lastReply: entry?.lastReply ?? null,
    ...(working && typeof entry?.turnStartedAt === "number" ? { turnStartedAt: entry.turnStartedAt } : {}),
    ...(light === "failed" && typeof entry?.failureReason === "string" && entry.failureReason ? { failureReason: entry.failureReason } : {}),
  };
}
