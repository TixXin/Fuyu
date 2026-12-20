export const DEMO_BLOCKED_ROUTES = ["/notifications", "/self-host", "/computers", "/scan"] as const;

const CONTROL_CHARS = /[\u0000-\u001F\u007F]/g;

export function firstParam(value: unknown, maxLen = 200): string | undefined {
  const raw = Array.isArray(value) ? value[0] : value;
  if (typeof raw !== "string") return undefined;
  const cleaned = raw.replace(CONTROL_CHARS, "").trim();
  if (!cleaned) return undefined;
  return cleaned.length > maxLen ? cleaned.slice(0, maxLen) : cleaned;
}

export type SessionRouteParams = {
  desktopId?: string;
  provider: string;
  sessionId: string;
  title?: string;
  light?: string;
  cwd?: string;
  pending?: boolean;
};

export function normalizeSessionParams(raw: Record<string, unknown> | null | undefined): SessionRouteParams {
  const pending = firstParam(raw?.pending, 8) === "1";
  return {
    desktopId: firstParam(raw?.desktopId, 128),
    provider: firstParam(raw?.provider, 40) ?? "",
    sessionId: firstParam(raw?.sessionId, 200) ?? "",
    title: firstParam(raw?.title, 200),
    light: firstParam(raw?.light, 32),
    cwd: firstParam(raw?.cwd, 512),
    ...(pending ? { pending: true } : {}),
  };
}

export function buildSessionRouteParams(input: {
  desktopId: string;
  provider: string;
  sessionId: string;
  title?: string | null;
  light?: string | null;
  cwd?: string | null;
}): Record<string, string> {
  const params: Record<string, string> = {
    desktopId: input.desktopId,
    provider: input.provider,
    sessionId: input.sessionId,
  };
  const title = firstParam(input.title, 200);
  if (title) params.title = title;
  const light = firstParam(input.light, 32);
  if (light) params.light = light;
  const cwd = firstParam(input.cwd, 512);
  if (cwd) params.cwd = cwd;
  return params;
}

export type PluginCardRouteParams = {
  plugin?: string;
  surface?: string;
};

export function normalizePluginCardParams(raw: Record<string, unknown> | null | undefined): PluginCardRouteParams {
  return {
    plugin: firstParam(raw?.plugin, 80),
    surface: firstParam(raw?.surface, 80),
  };
}

export function isDemoBlockedRoute(pathname: string): boolean {
  const normalized = pathname.split("?")[0]?.replace(/\/+$/, "") || "/";
  return (DEMO_BLOCKED_ROUTES as readonly string[]).includes(normalized);
}
