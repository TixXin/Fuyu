import type { AiMessage } from "@fuyu/plugin-services";

export const MAX_QUESTION = 4000;
export const MAX_SENT_TURNS = 38;
export const MAX_SENT_CHARACTERS = 16_000;
const MAX_TODO_TITLE = 120;
const MAX_TODO_NOTE = 1000;

export type AskFailure =
  | { kind: "notConfigured" }
  | { kind: "aiOff" }
  | { kind: "failed"; error: unknown };

export type AskTurn = {
  id: number;
  question: string;
  answer: string;
  state: "asking" | "done" | "failed";
  failure: AskFailure | null;
};

export function questionOf(text: string): string {
  return text.trim().slice(0, MAX_QUESTION);
}

export function messagesFor(turns: readonly AskTurn[], question: string): { messages: AiMessage[]; trimmed: boolean } {
  const done = turns.filter((turn) => turn.state === "done" && turn.answer.trim());
  const kept: AskTurn[] = [];
  let characters = question.length;
  for (let index = done.length - 1; index >= 0; index -= 1) {
    const turn = done[index];
    const size = turn.question.length + turn.answer.length;
    if ((kept.length + 1) * 2 > MAX_SENT_TURNS || characters + size > MAX_SENT_CHARACTERS) break;
    kept.unshift(turn);
    characters += size;
  }
  const messages: AiMessage[] = kept.flatMap((turn) => [
    { role: "user" as const, text: turn.question },
    { role: "assistant" as const, text: turn.answer },
  ]);
  messages.push({ role: "user", text: question });
  return { messages, trimmed: kept.length < done.length };
}

export function failureOf(error: unknown): AskFailure {
  const code = (error as { code?: unknown } | null)?.code;
  if (code === "no-secret" || code === "no-address") return { kind: "notConfigured" };
  if (code === "not-ready") return { kind: "aiOff" };
  return { kind: "failed", error: reasonOf(error) };
}

export function reasonOf(error: unknown): unknown {
  const { code, message, data } = (error ?? {}) as { code?: unknown; message?: unknown; data?: { reason?: unknown; args?: unknown; detail?: unknown } };
  if (typeof data?.reason !== "string" || data.reason === "failed") return error;
  return { code: data.reason, message: typeof message === "string" ? message : String(code), args: data.args, detail: data.detail };
}

const LEADING_MARKS = /^(?:#{1,6}\s+|[-*+]\s+|\d+[.)]\s+|>\s*)+/;

export function todoFrom(answer: string): { title: string; note?: string } | null {
  const text = answer.trim();
  const first = text.split(/\r?\n/).map((line) => line.replace(LEADING_MARKS, "").replace(/\*\*|__|`/g, "").trim()).find(Boolean);
  if (!first) return null;
  const title = first.length > MAX_TODO_TITLE ? `${first.slice(0, MAX_TODO_TITLE - 1)}…` : first;
  return text === title ? { title } : { title, note: text.slice(0, MAX_TODO_NOTE) };
}

export function noteFrom(question: string, answer: string): string {
  return `${question.trim()}\n${answer.trim()}`;
}
