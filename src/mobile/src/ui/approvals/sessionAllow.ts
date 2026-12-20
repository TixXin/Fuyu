import type { Lang } from "../../i18n/format.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { readQuestions, validateSubmittedAnswers, type QuestionAnswers } from "./questionModel.ts";
import { visible } from "./visibleText.ts";

export type ApprovalDecisionChoice = "allow" | "deny" | "allowSession" | "answer";

export type SessionAllowKind = "commandPrefix" | "commandExact" | "path" | "tool" | "acceptEdits";

export type SessionAllow = {
  id: string;
  kind: SessionAllowKind;
  summary: { "zh-CN": string; en: string };
  rule?: string;
};

export type DecideOptions = {
  message?: string;
  sessionAllowId?: string;
  answers?: QuestionAnswers;
};

export type DecideRequestBuild =
  | {
      ok: true;
      payload: {
        id: number;
        decision: ApprovalDecisionChoice;
        message?: string;
        sessionAllowId?: string;
        answers?: QuestionAnswers;
      };
    }
  | { ok: false; errorKey: TextKey };

const ALLOWED_KINDS = new Set<SessionAllowKind>(["commandPrefix", "commandExact", "path", "tool", "acceptEdits"]);

function cleanText(value: unknown, max: number): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.replace(/[\u0000-\u001f\u007f]/g, " ").trim();
  return trimmed.length > 0 && [...trimmed].length <= max ? trimmed : null;
}

export function readSessionAllow(raw: unknown): SessionAllow | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const record = raw as Record<string, unknown>;
  const id = typeof record.id === "string" ? record.id.trim() : "";
  if (!id || [...id].length > 256 || /[\u0000-\u001f\u007f]/.test(id)) return null;
  const kind = record.kind as SessionAllowKind;
  if (!ALLOWED_KINDS.has(kind)) return null;
  if (!record.summary || typeof record.summary !== "object" || Array.isArray(record.summary)) return null;
  const summary = record.summary as Record<string, unknown>;
  const zh = cleanText(summary["zh-CN"], 240);
  const en = cleanText(summary.en, 240);
  if (!zh && !en) return null;
  const rule = cleanText(record.rule, 240);
  return {
    id,
    kind,
    summary: { "zh-CN": zh ?? (en as string), en: en ?? (zh as string) },
    ...(rule ? { rule } : {}),
  };
}

export function sessionAllowScope(allow: SessionAllow, lang: Lang): string {
  return visible(lang === "zh" ? allow.summary["zh-CN"] : allow.summary.en).text;
}

export function buildSessionAllowConfirm(
  params: { allow: SessionAllow; lang: Lang; sessionTitle: string; computerName: string; remoteHost?: string },
  t: (key: TextKey, values?: Record<string, string | number>) => string,
): { title: string; body: string; ok: string; cancel: string } {
  const scope = sessionAllowScope(params.allow, params.lang);
  const session = params.sessionTitle.trim() || t("sessionsUntitled");
  const desktop = params.computerName.trim() || t("settingsComputer");
  const host = visible(params.remoteHost?.trim() ?? "").text;
  const computer = host ? t("approvalSessionRemote", { host, computer: desktop }) : desktop;
  const rule = params.allow.rule ? visible(params.allow.rule).text : undefined;
  const body =
    rule && !scope.includes(rule)
      ? t("approvalSessionAskBodyWithRule", { scope, rule, session, computer })
      : t("approvalSessionAskBody", { scope, session, computer });
  return {
    title: t("approvalSessionAskTitle"),
    body,
    ok: t("approvalSessionConfirm"),
    cancel: t("cancel"),
  };
}

export function buildDecideRequest(
  item: { id: number; sessionAllow?: unknown; questions?: unknown } | null | undefined,
  decision: ApprovalDecisionChoice,
  options?: DecideOptions,
): DecideRequestBuild {
  if (!item || !Number.isInteger(item.id) || item.id < 0) {
    return { ok: false, errorKey: decision === "answer" ? "questionExpired" : "approvalScopeChanged" };
  }
  if (decision === "allow" || decision === "deny") {
    const message = options?.message?.trim();
    return {
      ok: true,
      payload: message ? { id: item.id, decision, message } : { id: item.id, decision },
    };
  }
  if (decision === "answer") {
    const questions = readQuestions(item.questions);
    if (!questions) {
      return { ok: false, errorKey: "approvalAnswerOnComputer" };
    }
    const answers = validateSubmittedAnswers(questions, options?.answers);
    if (!answers) {
      return { ok: false, errorKey: "questionAnswerIncomplete" };
    }
    return {
      ok: true,
      payload: { id: item.id, decision: "answer", answers },
    };
  }
  const allow = readSessionAllow(item.sessionAllow);
  const expected = options?.sessionAllowId?.trim() ?? "";
  if (!allow || !expected || allow.id !== expected) {
    return { ok: false, errorKey: "approvalScopeChanged" };
  }
  return {
    ok: true,
    payload: { id: item.id, decision: "allowSession", sessionAllowId: allow.id },
  };
}

export function approvalErrorKey(code: string | null, decision?: ApprovalDecisionChoice): TextKey | null {
  if (!code) return null;
  if (decision === "answer") {
    if (code === "NOT_PERMITTED" || code === "PERMISSION_DENIED") return "questionNotGranted";
    if (code === "UNSUPPORTED_KIND") return "approvalAnswerOnComputer";
    if (code === "ALREADY_DECIDED") return "questionAlreadyAnswered";
    if (code === "NOT_FOUND") return "questionExpired";
    if (code === "BAD_PARAMS") return "questionAnswerIncomplete";
    return null;
  }
  if (code === "SCOPE_MISMATCH" || code === "NOT_FOUND") return "approvalScopeChanged";
  if (code === "NOT_PERMITTED" || code === "PERMISSION_DENIED") return "approvalSessionNotGranted";
  if (code === "ALREADY_DECIDED") return "approvalAlreadyDecided";
  return null;
}
