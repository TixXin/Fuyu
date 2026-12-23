import type { AiMessage } from "@fuyu/plugin-services";

export const MAX_SENT_TEXT = 12_000;
const MAX_TODO_TITLE = 120;
const MAX_TODO_NOTE = 1000;

export type AiActionId = "explain" | "summarize" | "rewrite";
export type BuiltInActionId = "translate" | AiActionId | "todo" | "search" | "ask";

export type ActionAvailability = {
  translate: boolean;
  ai: boolean;
  todo: boolean;
  search: boolean;
  ask: boolean;
};

export type ActionFailure =
  | { kind: "notConfigured" }
  | { kind: "off" }
  | { kind: "failed"; error: unknown };

const AI_ACTIONS: readonly AiActionId[] = ["explain", "summarize", "rewrite"];

export function isAiAction(id: string): id is AiActionId {
  return (AI_ACTIONS as readonly string[]).includes(id);
}

export function builtInActions(available: ActionAvailability): BuiltInActionId[] {
  const list: BuiltInActionId[] = [];
  if (available.translate) list.push("translate");
  if (available.ai) list.push(...AI_ACTIONS);
  if (available.todo) list.push("todo");
  if (available.search) list.push("search");
  if (available.ask) list.push("ask");
  return list;
}

const SYSTEM: Record<"zh" | "en", Record<AiActionId, string>> = {
  zh: {
    explain: "用户会给你一段从别的应用里选中的文字。用简体中文简洁地解释它：说清楚是什么意思，涉及的术语或背景各用一两句话交代。不要复述原文，不要寒暄。",
    summarize: "用户会给你一段从别的应用里选中的文字。用简体中文把要点总结成几条，每条一句话，按重要程度排。不要复述原文，不要寒暄。",
    rewrite: "用户会给你一段从别的应用里选中的文字。把它改写得更清楚、通顺，保持原意，也保持原来的语言和语气。只输出改写后的文字，不加说明。",
  },
  en: {
    explain: "The user gives you text selected in another app. Explain it briefly in English: what it means, with a sentence or two on any terms or background. Do not repeat the text and do not add pleasantries.",
    summarize: "The user gives you text selected in another app. Summarize its key points in English as a few one-sentence bullets, most important first. Do not repeat the text and do not add pleasantries.",
    rewrite: "The user gives you text selected in another app. Rewrite it to be clearer and smoother, keeping its meaning, language and tone. Reply with the rewritten text only.",
  },
};

export function aiRequestFor(action: AiActionId, text: string, locale: "zh" | "en"): { system: string; messages: AiMessage[] } {
  return { system: SYSTEM[locale][action], messages: [{ role: "user", text: text.trim().slice(0, MAX_SENT_TEXT) }] };
}

export const isCut = (action: string, text: string) => isAiAction(action) && text.trim().length > MAX_SENT_TEXT;

export function failureOf(error: unknown): ActionFailure {
  const code = (error as { code?: unknown } | null)?.code;
  if (code === "no-secret" || code === "no-address") return { kind: "notConfigured" };
  if (code === "not-ready") return { kind: "off" };
  return { kind: "failed", error: reasonOf(error) };
}

function reasonOf(error: unknown): unknown {
  const { code, message, data } = (error ?? {}) as { code?: unknown; message?: unknown; data?: { reason?: unknown; args?: unknown; detail?: unknown } };
  if (typeof data?.reason !== "string" || data.reason === "failed") return error;
  return { code: data.reason, message: typeof message === "string" ? message : String(code), args: data.args, detail: data.detail };
}

export function todoOf(text: string): { title: string; note?: string } | null {
  const lines = text.trim().split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
  const first = lines[0];
  if (!first) return null;
  const title = first.length > MAX_TODO_TITLE ? `${first.slice(0, MAX_TODO_TITLE - 1)}…` : first;
  const whole = lines.join("\n");
  return whole === title ? { title } : { title, note: whole.slice(0, MAX_TODO_NOTE) };
}

export function searchQueryOf(text: string): string {
  return text.replace(/\s+/g, " ").trim().slice(0, 500);
}
