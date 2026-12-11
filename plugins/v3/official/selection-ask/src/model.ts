import type { Locale } from "./locale.ts";

export type AskMode = "explain" | "translate" | "summarize" | "custom";
export type AskStatus = "idle" | "reading" | "asking" | "done" | "error";
export type AskProblem = "no-selection" | "not-granted" | "os-not-ready" | "no-service" | "ai-not-ready" | "failed";
export type SelectionSource = "accessibility" | "clipboard";

export const PRESET_MODES: readonly AskMode[] = ["explain", "translate", "summarize"];
export const MAX_QUESTION = 500;

export interface AskState {
  status: AskStatus;
  selection: string | null;
  truncated: boolean;
  app: string | null;
  source: SelectionSource | null;
  mode: AskMode;
  question: string;
  answer: string;
  problem: AskProblem | null;
  detail: string | null;
  updatedAt: number;
}

export const EMPTY_STATE: AskState = {
  status: "idle",
  selection: null,
  truncated: false,
  app: null,
  source: null,
  mode: "explain",
  question: "",
  answer: "",
  problem: null,
  detail: null,
  updatedAt: 0,
};

export const METHODS = {
  getState: "selection-ask.getState",
  ask: "selection-ask.ask",
} as const;

export const TOPICS = {
  state: "selection-ask.state",
} as const;

const INSTRUCTIONS: Record<Locale, Record<Exclude<AskMode, "custom">, string>> = {
  "zh-CN": {
    explain: "用简洁的中文解释下面这段文字，需要时补充背景。",
    translate: "把下面这段文字翻译成中文；如果它已经是中文，就翻译成英文。只给出译文。",
    summarize: "用几句话总结下面这段文字的要点。",
  },
  en: {
    explain: "Explain the following text concisely in English, adding background where it helps.",
    translate: "Translate the following text into English; if it is already English, translate it into Chinese. Reply with the translation only.",
    summarize: "Summarize the key points of the following text in a few sentences.",
  },
};

const SYSTEM: Record<Locale, string> = {
  "zh-CN": "你是浮屿里的助手。用户在别的应用里选中了一段文字来问你。回答要直接、简短，用 Markdown 以外的纯文本。",
  en: "You are the assistant inside Fuyu. The user selected some text in another app and is asking about it. Answer directly and briefly, in plain text.",
};

export function isAskMode(value: unknown): value is AskMode {
  return value === "explain" || value === "translate" || value === "summarize" || value === "custom";
}

export function buildPrompt(mode: AskMode, question: string, selection: string, locale: Locale): { system: string; user: string } {
  const asked = question.trim().slice(0, MAX_QUESTION);
  const instruction = mode === "custom" && asked ? asked : INSTRUCTIONS[locale][mode === "custom" ? "explain" : mode];
  return { system: SYSTEM[locale], user: `${instruction}\n\n"""\n${selection}\n"""` };
}

export function problemOf(error: unknown): AskProblem {
  const shaped = typeof error === "object" && error !== null ? (error as { code?: unknown; data?: { service?: unknown } }) : {};
  const code = typeof shaped.code === "string" ? shaped.code : "";
  if (code === "permission-denied" || code === "permission-undeclared" || code === "forbidden") return "not-granted";
  if (code === "not-ready" && shaped.data?.service) return "no-service";
  if (code === "not-ready") return "os-not-ready";
  if (code === "no-method" || code === "experimental-required") return "no-service";
  return "failed";
}

export function detailOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
