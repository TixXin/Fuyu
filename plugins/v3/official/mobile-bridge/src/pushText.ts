import type { PushOpen } from "../../../../../packages/mobile-client/src/index.mjs";
import { AGENTS as DESKTOP_AGENTS } from "../../../../../src/desktop/ui/features/agent-status/agents.ts";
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

export function sessionNotice(kind: "attention" | "done" | "error", session: SessionLike, desktop: string, language: "zh" | "en"): Notice {
  const safeTitle = session.title ? redactPushText(session.title) : "";
  const name = cut(safeTitle || agentName(session.provider), 40);
  const zh = { attention: "等你回话", done: "这一轮做完了", error: "出错了" }[kind];
  const en = { attention: "is waiting for you", done: "finished this turn", error: "ran into an error" }[kind];
  const fallback = language === "zh" ? "点开看看" : "Tap to see";
  const reply = session.lastReply ? redactPushText(session.lastReply) : "";
  return {
    kind,
    title: heading(desktop, language === "zh" ? `${name} ${zh}` : `${name} ${en}`),
    body: cut(reply || fallback, 240) || fallback,
    open: { screen: "session", provider: session.provider, sessionId: session.sessionId },
  };
}

export function closedNotice(decision: string | undefined, language: "zh" | "en"): Notice {
  const zh = decision === "allow" ? "已允许" : decision === "deny" ? "已拒绝" : decision === "answer" ? "已回答" : "已结束，不用再处理";
  const en = decision === "allow" ? "Allowed" : decision === "deny" ? "Denied" : decision === "answer" ? "Answered" : "Closed, nothing left to do";
  return language === "zh" ? { kind: "closed", title: "这条审批已处理", body: zh } : { kind: "closed", title: "This approval was handled", body: en };
}
