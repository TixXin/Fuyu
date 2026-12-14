export type PushScreen = "approval" | "session" | "home";
export type PushTarget = { desktopId: string; screen: PushScreen; provider?: string; sessionId?: string; approvalId?: string };

const DESKTOP_ID = /^[A-Za-z0-9_-]{8,128}$/;
const PROVIDER = /^[A-Za-z0-9_.-]{1,40}$/;
const SESSION_ID = /^[A-Za-z0-9_.:@/-]{1,200}$/;
const APPROVAL_ID = /^[0-9]{1,12}$/;

function text(value: unknown): string | undefined {
  const first = Array.isArray(value) ? value[0] : value;
  return typeof first === "string" && first.length <= 512 ? first : undefined;
}

export function parsePushTarget(input: unknown): PushTarget | null {
  if (!input || typeof input !== "object") return null;
  const record = input as Record<string, unknown>;
  const desktopId = text(record.desktopId);
  if (!desktopId || !DESKTOP_ID.test(desktopId)) return null;
  const screen = text(record.screen);
  const provider = text(record.provider);
  const sessionId = text(record.sessionId);
  const approvalId = text(record.approvalId);
  const hasApprovalId = record.approvalId !== undefined;
  const target: PushTarget = { desktopId, screen: "home" };
  if (screen === "approval" && (!hasApprovalId || (approvalId !== undefined && APPROVAL_ID.test(approvalId)))) {
    target.screen = "approval";
    if (approvalId) target.approvalId = approvalId;
  } else if (screen === "session" && provider && sessionId && PROVIDER.test(provider) && SESSION_ID.test(sessionId)) {
    target.screen = "session";
    target.provider = provider;
    target.sessionId = sessionId;
  }
  if (target.screen === "approval" && provider && sessionId && PROVIDER.test(provider) && SESSION_ID.test(sessionId)) {
    target.provider = provider;
    target.sessionId = sessionId;
  }
  return target;
}

export function notificationRecord(data: unknown): Record<string, unknown> | null {
  if (!data || typeof data !== "object") return null;
  const record = data as Record<string, unknown>;
  const nested = record.body;
  return nested && typeof nested === "object" && !Array.isArray(nested) ? (nested as Record<string, unknown>) : record;
}

export function targetFromNotificationData(data: unknown): PushTarget | null {
  return parsePushTarget(notificationRecord(data));
}

export function targetParams(target: PushTarget): Record<string, string> {
  const params: Record<string, string> = { desktopId: target.desktopId, screen: target.screen };
  if (target.provider) params.provider = target.provider;
  if (target.sessionId) params.sessionId = target.sessionId;
  if (target.approvalId) params.approvalId = target.approvalId;
  return params;
}

export type OpenContext = { paired: boolean; online: boolean; waiting: number[] | null };
export type OpenNotice = "handled" | "offline";
export type OpenPlan =
  | { route: "home" }
  | { route: "approvals"; notice: OpenNotice | null }
  | { route: "session"; params: { desktopId: string; provider: string; sessionId: string } };

export function planOpen(target: PushTarget | null, context: OpenContext): OpenPlan {
  if (!target || !context.paired || target.screen === "home") return { route: "home" };
  if (target.screen === "session" && target.provider && target.sessionId) return { route: "session", params: { desktopId: target.desktopId, provider: target.provider, sessionId: target.sessionId } };
  if (target.screen !== "approval") return { route: "home" };
  if (!context.online || context.waiting === null) return { route: "approvals", notice: "offline" };
  if (target.approvalId && !context.waiting.includes(Number(target.approvalId))) return { route: "approvals", notice: "handled" };
  return { route: "approvals", notice: null };
}
