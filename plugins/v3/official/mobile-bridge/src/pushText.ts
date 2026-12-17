import type { PushOpen, PushSessionRef } from "../../../../../packages/mobile-client/src/index.mjs";
import { AGENTS as DESKTOP_AGENTS } from "../../../../../src/desktop/ui/features/agent-status/agents.ts";
import type { QuotaAlertEvent } from "./agentUsage.ts";
import { redactPushText } from "./pushRedact.ts";

export type NoticeKind = "approval" | "attention" | "done" | "error" | "closed";

export interface Notice {
  kind: NoticeKind;
  title: string;
  body: string;
  open?: PushOpen;
}

interface ApprovalLike {
  id: number;
  kind: string;
  agent: string;
  sessionId: string;
  toolName: string;
  toolInput: unknown;
  questions?: unknown;
}

interface SessionLike {
  provider: string;
  sessionId: string;
  title: string | null;
  lastReply?: string;
}

const AGENT_ALIASES: Record<string, string> = {
  claude: DESKTOP_AGENTS.claudeCode.label,
  "claude-code": DESKTOP_AGENTS.claudeCode.label,
  agy: DESKTOP_AGENTS.antigravity.label,
  deepseek: "DeepSeek",
  gemini: "Gemini",
};
const DETAIL_KEYS = ["command", "file_path", "path", "url", "pattern", "description", "prompt", "question"];

function cut(text: string, max: number): string {
  const chars = [...text.replace(/\s+/g, " ").trim()];
  return chars.length > max ? `${chars.slice(0, max - 1).join("")}…` : chars.join("");
}

export function agentName(provider: string): string {
  const known = DESKTOP_AGENTS[provider as keyof typeof DESKTOP_AGENTS];
  if (known) return known.label;
  return AGENT_ALIASES[provider] ?? provider;
}

function firstQuestion(list: unknown): string {
  if (!Array.isArray(list)) return "";
  for (const entry of list) {
    if (!entry || typeof entry !== "object") continue;
    const text = (entry as Record<string, unknown>).question;
    if (typeof text === "string" && text.trim()) return text.trim();
  }
  return "";
}

function detailOf(input: unknown): string {
  if (typeof input === "string") return input;
  if (!input || typeof input !== "object") return "";
  const record = input as Record<string, unknown>;
  const fromQuestions = firstQuestion(record.questions);
  if (fromQuestions) return fromQuestions;
  for (const key of DETAIL_KEYS) if (typeof record[key] === "string" && record[key]) return record[key] as string;
  return "";
}

function heading(desktop: string, what: string): string {
  return cut(desktop ? `${desktop} · ${what}` : what, 80);
}

export function approvalNotice(approval: ApprovalLike, desktop: string, language: "zh" | "en"): Notice {
  const agent = agentName(approval.agent);
  const question = approval.kind === "question";
  const what = language === "zh" ? `${agent}${question ? " 有问题问你" : " 等你批准"}` : `${agent} ${question ? "has a question" : "needs your approval"}`;
  const rawDetail = question ? firstQuestion(approval.questions) || detailOf(approval.toolInput) : detailOf(approval.toolInput);
  const detail = redactPushText(rawDetail);
  const body = question
    ? detail || (language === "zh" ? "点开回答" : "Tap to answer")
    : detail
      ? `${approval.toolName}: ${detail}`
      : approval.toolName || (language === "zh" ? "点开处理" : "Tap to answer");
  return {
    kind: "approval",
    title: heading(desktop, what),
    body: cut(body, 240) || "…",
    open: { screen: "approval", provider: approval.agent, sessionId: approval.sessionId, approvalId: String(approval.id) },
  };
}

const MONTHS_EN = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

function pad2(value: number): string {
  return String(value).padStart(2, "0");
}

export function formatQuotaResetClock(resetsAt: number | null, now: number, language: "zh" | "en"): string | null {
  if (typeof resetsAt !== "number" || !Number.isFinite(resetsAt) || resetsAt <= now) return null;
  const target = new Date(resetsAt);
  const current = new Date(now);
  const clock = `${pad2(target.getHours())}:${pad2(target.getMinutes())}`;
  const sameDay = target.getFullYear() === current.getFullYear() && target.getMonth() === current.getMonth() && target.getDate() === current.getDate();
  if (sameDay) return clock;
  if (language === "zh") return `${target.getMonth() + 1}月${target.getDate()}日 ${clock}`;
  return `${MONTHS_EN[target.getMonth()]} ${target.getDate()} ${clock}`;
}

export function sessionNotice(kind: "attention" | "done" | "error", session: SessionLike, desktop: string, language: "zh" | "en"): Notice {
  const safeTitle = session.title ? redactPushText(session.title) : "";
  const name = cut(safeTitle || agentName(session.provider), 40);
  const zh = { attention: "等你回复", done: "这一轮做完了", error: "出错了" }[kind];
  const en = { attention: "is waiting for your reply", done: "finished this turn", error: "ran into an error" }[kind];
  const fallback = language === "zh" ? "点开看看" : "Tap to see";
  const reply = session.lastReply ? redactPushText(session.lastReply) : "";
  return {
    kind,
    title: heading(desktop, language === "zh" ? `${name} ${zh}` : `${name} ${en}`),
    body: cut(reply || fallback, 240) || fallback,
    open: { screen: "session", provider: session.provider, sessionId: session.sessionId },
  };
}

const QUOTA_WINDOW_LABELS: Record<string, { zh: string; en: string }> = {
  day: { zh: "每日", en: "Daily" },
  month: { zh: "本月", en: "This month" },
  gemini5h: { zh: "Gemini · 5 小时", en: "Gemini 5h" },
  gemini7d: { zh: "Gemini · 每周", en: "Gemini 7d" },
  "3p5h": { zh: "Claude / GPT · 5 小时", en: "Claude / GPT 5h" },
  "3p7d": { zh: "Claude / GPT · 每周", en: "Claude / GPT 7d" },
  cursorauto: { zh: "自动模式", en: "Auto mode" },
  cursorapi: { zh: "按量调用", en: "On-demand" },
  mcpmonth: { zh: "扩展工具 · 本月", en: "MCP this month" },
};

function quotaWindowLabel(alert: QuotaAlertEvent, language: "zh" | "en"): string | null {
  const named = alert.windowName?.trim();
  if (named) {
    const known = QUOTA_WINDOW_LABELS[named.toLowerCase()];
    return known ? known[language] : named;
  }
  if (alert.window === "fiveHour") return language === "zh" ? "5 小时" : "5h";
  if (alert.window === "sevenDay") return language === "zh" ? "每周" : "Weekly";
  return null;
}

export function quotaAlertNotice(
  alert: QuotaAlertEvent,
  desktop: string,
  language: "zh" | "en",
  targetSession?: PushSessionRef | null,
  now = Date.now(),
): Notice {
  const agent = agentName(alert.provider);
  const windowLabel = quotaWindowLabel(alert, language);
  const clock = formatQuotaResetClock(alert.resetsAt, now, language);
  const title = heading(desktop, language === "zh" ? `${agent} 额度用完` : `${agent} quota reached`);
  const prefixZh = windowLabel ? `${windowLabel}额度用完` : "额度用完";
  const prefixEn = windowLabel ? `${windowLabel} quota reached` : "Quota reached";
  const body = language === "zh"
    ? (clock ? `${prefixZh}，${clock} 刷新。等刷新后再继续就行。` : `${prefixZh}，等待刷新。等刷新后再继续就行。`)
    : (clock ? `${prefixEn}, resets ${clock}. Continue after it resets.` : `${prefixEn}, waiting for reset. Continue after it resets.`);
  return {
    kind: "error",
    title,
    body: cut(body, 240),
    open: targetSession ? { screen: "session", provider: targetSession.provider, sessionId: targetSession.sessionId } : { screen: "home" },
  };
}

export function closedNotice(decision: string | undefined, language: "zh" | "en"): Notice {
  const zh = decision === "allow" ? "已允许" : decision === "deny" ? "已拒绝" : decision === "answer" ? "已回答" : "已结束，不用再处理";
  const en = decision === "allow" ? "Allowed" : decision === "deny" ? "Denied" : decision === "answer" ? "Answered" : "Closed, nothing left to do";
  return language === "zh" ? { kind: "closed", title: "这条审批已处理", body: zh } : { kind: "closed", title: "This approval was handled", body: en };
}
