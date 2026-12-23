import type { AiMessage } from "@fuyu/plugin-services";

export const MAX_QUESTION = 12_000;
export const MAX_QUEUED = 5;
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

export type QueuedQuestion = {
  id: number;
  text: string;
};

export function questionOf(text: string): string {
  return text.trim();
}

export const isTooLong = (text: string) => questionOf(text).length > MAX_QUESTION;

type GraphemeSegmenter = new (locale: undefined, options: { granularity: "grapheme" }) => { segment: (text: string) => Iterable<{ index: number }> };
const CUT_WINDOW = 256;

function cutWhole(text: string, max: number): string {
  if (text.length <= max) return text;
  const { Segmenter } = Intl as unknown as { Segmenter?: GraphemeSegmenter };
  if (!Segmenter) return text.slice(0, max).replace(/[\ud800-\udbff]$/, "");
  const from = Math.max(0, max - CUT_WINDOW);
  let end = from;
  for (const { index } of new Segmenter(undefined, { granularity: "grapheme" }).segment(text.slice(from, max + CUT_WINDOW))) {
    if (from + index > max) break;
    end = from + index;
  }
  return text.slice(0, end);
}

export function withPassage(typed: string, passage: string): { question: string; taken: number } {
  const question = questionOf(typed);
  if (!passage) return { question, taken: 0 };
  const lead = question ? `${question}\n\n` : "";
  const cut = cutWhole(passage, Math.max(0, MAX_QUESTION - lead.length));
  return cut ? { question: `${lead}${cut}`, taken: cut.length } : { question, taken: 0 };
}

export function withSpoken(typed: string, spoken: string): string {
  const before = typed.trim();
  return before ? `${before}${/[\x21-\x7e]$/.test(before) ? " " : ""}${spoken}` : spoken;
}

export function enqueueQuestion(queue: readonly QueuedQuestion[], text: string, id: number): { queue: QueuedQuestion[]; added: boolean } {
  const question = questionOf(text);
  if (!question || queue.length >= MAX_QUEUED) return { queue: [...queue], added: false };
  return { queue: [...queue, { id, text: question }], added: true };
}

export function updateQueuedQuestion(queue: readonly QueuedQuestion[], id: number, text: string): QueuedQuestion[] {
  const question = questionOf(text);
  if (!question) return queue.filter((item) => item.id !== id);
  return queue.map((item) => (item.id === id ? { ...item, text: question } : item));
}

export function removeQueuedQuestion(queue: readonly QueuedQuestion[], id: number): QueuedQuestion[] {
  return queue.filter((item) => item.id !== id);
}

export function shiftQueuedQuestion(queue: readonly QueuedQuestion[], editing: number | null = null): { next: QueuedQuestion | null; rest: QueuedQuestion[] } {
  if (queue.length === 0 || queue[0].id === editing) return { next: null, rest: [...queue] };
  return { next: queue[0], rest: queue.slice(1) };
}

export function truncateForEdit(turns: readonly AskTurn[], turnId: number): AskTurn[] {
  const index = turns.findIndex((turn) => turn.id === turnId);
  return index >= 0 ? turns.slice(0, index) : [...turns];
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
