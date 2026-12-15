import type { ApprovalDecideParams, ApprovalDecideResult, ApprovalItem, ApprovalList, ApprovalPermissionStatus, ApprovalSessionAllow, ApprovalSessionAllowKind } from "@fuyu/plugin-services";
import { parsePhoneAnswers, validQuestions } from "./approvalQuestion.ts";
import { integer, ParamError, text } from "./model.ts";

const ALLOWED_KINDS = new Set<ApprovalSessionAllowKind>(["commandPrefix", "commandExact", "path", "tool", "acceptEdits"]);

const ERROR_CODES: Record<string, string> = {
  "bad-params": "BAD_PARAMS",
  "scope-mismatch": "SCOPE_MISMATCH",
  "not-permitted": "NOT_PERMITTED",
  "permission-denied": "PERMISSION_DENIED",
  "permission-undeclared": "PERMISSION_DENIED",
  "not-found": "NOT_FOUND",
  "already-decided": "ALREADY_DECIDED",
  "rate-limited": "RATE_LIMITED",
  "unsupported-kind": "UNSUPPORTED_KIND",
};

export interface ApprovalsBridgeClient {
  list(): Promise<ApprovalList>;
  decide(params: ApprovalDecideParams): Promise<ApprovalDecideResult>;
  permission?: () => Promise<ApprovalPermissionStatus>;
}

function bridgeError(code: string, message: string): Error & { code: string } {
  return Object.assign(new Error(message), { code });
}

function cleanLine(value: unknown, max: number): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.replace(/[\u0000-\u001f\u007f]/g, " ").trim();
  return trimmed.length > 0 && [...trimmed].length <= max ? trimmed : null;
}

export function validSessionAllow(raw: unknown): ApprovalSessionAllow | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const record = raw as Record<string, unknown>;
  const id = typeof record.id === "string" ? record.id.trim() : "";
  if (!id || [...id].length > 256 || /[\u0000-\u001f\u007f]/.test(id)) return null;
  const kind = record.kind as ApprovalSessionAllowKind;
  if (!ALLOWED_KINDS.has(kind)) return null;
  if (!record.summary || typeof record.summary !== "object" || Array.isArray(record.summary)) return null;
  const summary = record.summary as Record<string, unknown>;
  const zh = cleanLine(summary["zh-CN"], 240);
  const en = cleanLine(summary.en, 240);
  if (!zh && !en) return null;
  const rule = cleanLine(record.rule, 240);
  return {
    id,
    kind,
    summary: { "zh-CN": zh ?? (en as string), en: en ?? (zh as string) },
    ...(rule ? { rule } : {}),
  };
}

export async function canAllowSession(approvals: Pick<ApprovalsBridgeClient, "permission">): Promise<boolean> {
  if (typeof approvals.permission !== "function") return false;
  const status = await approvals.permission().catch(() => null);
  return status?.decideGrant === "allow-session-and-deny";
}

export function stripOrNormalizeApproval<T extends Record<string, unknown>>(item: T, allowSession: boolean): T {
  const { sessionAllow, questions, ...rest } = item;
  if (rest.kind === "question") {
    const parsedQuestions = rest.canDecide === true ? validQuestions(questions) : null;
    return {
      ...rest,
      canDecide: parsedQuestions !== null,
      ...(parsedQuestions ? { questions: parsedQuestions } : {}),
    } as unknown as T;
  }
  if (!allowSession) return rest as T;
  const valid = validSessionAllow(sessionAllow);
  return (valid ? { ...rest, sessionAllow: valid } : rest) as T;
}

export async function listApprovalsForPhone(approvals: ApprovalsBridgeClient): Promise<ApprovalList> {
  const [listed, allowSession] = await Promise.all([approvals.list(), canAllowSession(approvals)]);
  const items = Array.isArray(listed?.approvals)
    ? listed.approvals.map((item) => stripOrNormalizeApproval(item as unknown as Record<string, unknown>, allowSession) as unknown as ApprovalItem)
    : [];
  return { ...listed, approvals: items };
}

export async function arrivedApprovalForPhone(approvals: ApprovalsBridgeClient, data: unknown): Promise<unknown> {
  if (!data || typeof data !== "object" || Array.isArray(data)) return data;
  const allowSession = await canAllowSession(approvals);
  const record = data as Record<string, unknown>;
  if (!record.approval || typeof record.approval !== "object" || Array.isArray(record.approval)) return data;
  return { ...record, approval: stripOrNormalizeApproval(record.approval as Record<string, unknown>, allowSession) };
}

function mapApprovalError(error: unknown, fallbackNotPermitted = false): never {
  const rawCode = typeof (error as { code?: unknown })?.code === "string" ? (error as { code: string }).code : "";
  const message = error instanceof Error ? error.message : String(error);
  if (fallbackNotPermitted && rawCode === "bad-params") {
    throw bridgeError("NOT_PERMITTED", "Session-wide approval is not supported or not permitted on this desktop.");
  }
  const mapped = ERROR_CODES[rawCode] ?? (rawCode || "FAILED");
  throw bridgeError(mapped, message);
}

export async function decideApprovalForPhone(approvals: ApprovalsBridgeClient, params: Record<string, unknown>): Promise<ApprovalDecideResult> {
  const id = integer(params, "id", 0, Number.MAX_SAFE_INTEGER) as number;
  const decision = params.decision;
  if (decision !== "allow" && decision !== "deny" && decision !== "allowSession" && decision !== "answer") {
    throw new ParamError("decision must be allow, deny, allowSession or answer");
  }
  if (decision === "answer") {
    if (params.message !== undefined) throw new ParamError("message is not accepted when decision is answer");
    if (params.sessionAllowId !== undefined) throw new ParamError("sessionAllowId is only valid for allowSession");
    const answers = parsePhoneAnswers(params.answers);
    try {
      return await approvals.decide({ id, decision: "answer", answers });
    } catch (error) {
      mapApprovalError(error);
    }
  }
  if (params.answers !== undefined) throw new ParamError("answers is only valid for answer");
  const message = text(params, "message", 2000, true);
  if (decision !== "allowSession") {
    if (params.sessionAllowId !== undefined) throw new ParamError("sessionAllowId is only valid for allowSession");
    try {
      return await approvals.decide({ id, decision, ...(message ? { message } : {}) });
    } catch (error) {
      mapApprovalError(error);
    }
  }
  const rawScopeId = text(params, "sessionAllowId", 256) as string;
  const sessionAllowId = rawScopeId.trim();
  if (!sessionAllowId || /[\u0000-\u001f\u007f]/.test(sessionAllowId)) {
    throw new ParamError("sessionAllowId must be non-empty printable text");
  }
  const status = typeof approvals.permission === "function" ? await approvals.permission().catch(() => null) : null;
  if (status?.decideGrant === "none") {
    throw bridgeError("PERMISSION_DENIED", "Phone remote is not authorized to decide agent approvals.");
  }
  const grantedSession = status?.decideGrant === "allow-session-and-deny";
  if (grantedSession) {
    const listed = await approvals.list();
    const active = Array.isArray(listed?.approvals) ? listed.approvals.find((item) => item.id === id) : undefined;
    if (!active) throw bridgeError("NOT_FOUND", "This approval request has already closed.");
    const activeAllow = validSessionAllow(active.sessionAllow);
    if (!activeAllow || activeAllow.id !== sessionAllowId) {
      throw bridgeError("SCOPE_MISMATCH", "The approval scope no longer matches the active request.");
    }
  } else if (status === null) {
    throw bridgeError("NOT_PERMITTED", "Session-wide approval is not available on this desktop.");
  }
  try {
    return await approvals.decide({ id, decision: "allowSession", sessionAllowId, ...(message ? { message } : {}) });
  } catch (error) {
    mapApprovalError(error, !grantedSession);
  }
}
