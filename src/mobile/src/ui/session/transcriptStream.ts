import type { Message } from "./MessageView.tsx";

export const STREAM_STALE_MS = 3000;
export const STREAM_PACE_MS = 32;

export type TranscriptStreamEvent = {
  provider: string;
  sessionId: string;
  streamId: string;
  phase: "delta" | "done" | "abort";
  seq: number;
  baseSeq?: number;
  messageId?: string;
  role?: "assistant";
  text?: string;
  thinking?: string;
  mode?: "append" | "replace";
  updatedAt?: number;
};

export type StreamDraft = {
  streamId: string;
  seq: number;
  anchorSeq: number;
  messageId?: string;
  text: string;
  thinking: string;
  phase: "delta" | "done";
  updatedAt: number;
};

export function isStreamEvent(value: unknown): value is TranscriptStreamEvent {
  if (!value || typeof value !== "object" || Array.isArray(value)) return false;
  const item = value as Record<string, unknown>;
  if (typeof item.provider !== "string" || !item.provider) return false;
  if (typeof item.sessionId !== "string" || !item.sessionId) return false;
  if (typeof item.streamId !== "string" || !item.streamId) return false;
  if (item.phase !== "delta" && item.phase !== "done" && item.phase !== "abort") return false;
  if (typeof item.seq !== "number" || !Number.isSafeInteger(item.seq) || item.seq < 0) return false;
  return true;
}

function mergePiece(existing: string, incoming: string | undefined, replace: boolean): string {
  if (incoming === undefined) return existing;
  return replace ? incoming : existing + incoming;
}

export function applyStreamEvent(
  current: StreamDraft | null,
  event: TranscriptStreamEvent,
  latestFormalSeq: number | null,
  now = Date.now(),
): StreamDraft | null {
  if (event.phase === "abort") {
    return current && current.streamId === event.streamId ? null : current;
  }
  const replace = event.mode === "replace";
  const updatedAt = typeof event.updatedAt === "number" && Number.isFinite(event.updatedAt) ? event.updatedAt : now;
  const same = current && current.streamId === event.streamId;
  if (same && event.seq <= current.seq) return current;
  const baseText = same ? current.text : "";
  const baseThinking = same ? current.thinking : "";
  const text = mergePiece(baseText, typeof event.text === "string" ? event.text : undefined, replace);
  const thinking = mergePiece(baseThinking, typeof event.thinking === "string" ? event.thinking : undefined, replace);
  const messageId = typeof event.messageId === "string" && event.messageId ? event.messageId : same ? current.messageId : undefined;
  const anchorSeq = same ? current.anchorSeq : Math.max(latestFormalSeq ?? 0, typeof event.baseSeq === "number" && Number.isFinite(event.baseSeq) ? event.baseSeq : 0);
  if (event.phase === "done" && !text.trim() && !thinking.trim()) return null;
  return {
    streamId: event.streamId,
    seq: event.seq,
    anchorSeq,
    ...(messageId ? { messageId } : {}),
    text,
    thinking,
    phase: event.phase,
    updatedAt,
  };
}

function assistantTextOf(message: Message): string {
  return message.blocks
    .filter((block): block is { kind: "text"; text: string } => block.kind === "text")
    .map((block) => block.text)
    .join("\n")
    .trim();
}

function hasThinkingBlock(message: Message): boolean {
  return message.blocks.some((block) => block.kind === "thinking" && block.summary.trim().length > 0);
}

function textMatchesDraft(formal: string, draft: string): boolean {
  const cleanFormal = formal.trim();
  const cleanDraft = draft.trim();
  if (!cleanFormal || !cleanDraft) return false;
  return cleanFormal === cleanDraft || cleanFormal.startsWith(cleanDraft) || cleanDraft.startsWith(cleanFormal);
}

export function reconcileStreamDraft(
  draft: StreamDraft | null,
  messages: Message[],
): { draft: StreamDraft | null; replacedIds: string[] } {
  if (!draft || messages.length === 0) return { draft, replacedIds: [] };
  const draftText = draft.text.trim();
  const draftThinking = draft.thinking.trim();
  for (let i = messages.length - 1; i >= 0; i -= 1) {
    const message = messages[i];
    if (draft.messageId && message.id === draft.messageId) {
      return { draft: null, replacedIds: [message.id] };
    }
    if (message.role !== "assistant" || message.seq <= draft.anchorSeq) continue;
    const formalText = assistantTextOf(message);
    if (formalText) {
      if (draft.phase === "done" || textMatchesDraft(formalText, draftText)) {
        return { draft: null, replacedIds: [message.id] };
      }
    } else if (!draftText && draftThinking && draft.phase === "done" && hasThinkingBlock(message)) {
      return { draft: null, replacedIds: [message.id] };
    }
  }
  return { draft, replacedIds: [] };
}

export function shouldDropStaleDraft(
  draft: StreamDraft | null,
  working: boolean,
  now: number,
  staleAfterMs = STREAM_STALE_MS,
): boolean {
  if (!draft || working) return false;
  return draft.phase === "done" || now - draft.updatedAt >= staleAfterMs;
}

export function nextStreamShown(text: string, currentShown: number, reducedMotion: boolean): number {
  const target = text.length;
  if (reducedMotion || target <= currentShown) return target;
  const remaining = target - currentShown;
  const step = Math.max(4, Math.ceil(remaining / 5));
  let cut = Math.min(target, currentShown + step);
  if (cut < target) {
    const code = text.charCodeAt(cut - 1);
    if (code >= 0xd800 && code <= 0xdbff) cut += 1;
  }
  return Math.min(target, cut);
}
