import type { Lang } from "../i18n/format.ts";
import { insertTranscriptAtSelection, type TextSelection } from "../ui/session/voiceText.ts";

export const QUICK_REPLY_MAX_COUNT = 24;
export const QUICK_REPLY_MAX_LENGTH = 200;
export const QUICK_REPLIES_FILE = "fuyu-quick-replies-v1.json";
export const QUICK_REPLIES_WEB_KEY = "fuyu.quickReplies.v1";

export type QuickReplyItem = {
  id: string;
  text: string;
};

export type QuickReplyMutationError = "empty" | "too-long" | "limit" | "not-found";

export type QuickReplyMutationResult =
  | { ok: true; items: QuickReplyItem[] }
  | { ok: false; reason: QuickReplyMutationError };

export type QuickRepliesBackend = {
  read(): Promise<string | null>;
  write(content: string): Promise<void>;
  remove(): Promise<void>;
};

const CONTROL_CHARS = new RegExp("[\\x00-\\x08\\x0b\\x0c\\x0e-\\x1f\\x7f-\\x9f]", "g");

const DEFAULT_ZH: readonly QuickReplyItem[] = [
  { id: "default-continue", text: "继续" },
  { id: "default-retry", text: "重试" },
  { id: "default-explain", text: "解释一下你的思路" },
  { id: "default-pause", text: "先停下等我确认" },
];

const DEFAULT_EN: readonly QuickReplyItem[] = [
  { id: "default-continue", text: "Continue" },
  { id: "default-retry", text: "Retry" },
  { id: "default-explain", text: "Explain your reasoning" },
  { id: "default-pause", text: "Pause and wait for my confirmation" },
];

export function defaultQuickReplies(lang: Lang): QuickReplyItem[] {
  const source = lang === "zh" ? DEFAULT_ZH : DEFAULT_EN;
  return source.map((item) => ({ ...item }));
}

export function normalizeQuickReplyText(raw: string): string {
  if (typeof raw !== "string") return "";
  return raw
    .replace(/\r\n/g, " ")
    .replace(/[\r\n\t]/g, " ")
    .replace(CONTROL_CHARS, "")
    .replace(/\s+/g, " ")
    .trim();
}

export function parseStoredQuickReplies(raw: unknown): QuickReplyItem[] | null {
  if (raw === null || raw === undefined) return null;
  let list: unknown;
  if (Array.isArray(raw)) {
    list = raw;
  } else if (typeof raw === "object" && Array.isArray((raw as { items?: unknown }).items)) {
    list = (raw as { items: unknown[] }).items;
  } else {
    return null;
  }
  const seen = new Set<string>();
  const out: QuickReplyItem[] = [];
  for (const entry of list as unknown[]) {
    if (out.length >= QUICK_REPLY_MAX_COUNT) break;
    if (!entry || typeof entry !== "object" || Array.isArray(entry)) continue;
    const record = entry as Record<string, unknown>;
    const id = typeof record.id === "string" ? record.id.trim() : "";
    const text = normalizeQuickReplyText(typeof record.text === "string" ? record.text : "");
    if (!id || id.length > 80 || !text || text.length > QUICK_REPLY_MAX_LENGTH) continue;
    if (seen.has(id)) continue;
    seen.add(id);
    out.push({ id, text });
  }
  return out;
}

export function resolveQuickReplies(custom: readonly QuickReplyItem[] | null, lang: Lang): QuickReplyItem[] {
  if (custom === null) return defaultQuickReplies(lang);
  return custom.map((item) => ({ ...item }));
}

export function addQuickReply(
  list: readonly QuickReplyItem[],
  rawText: string,
  makeId: () => string,
): QuickReplyMutationResult {
  const text = normalizeQuickReplyText(rawText);
  if (!text) return { ok: false, reason: "empty" };
  if (text.length > QUICK_REPLY_MAX_LENGTH) return { ok: false, reason: "too-long" };
  if (list.length >= QUICK_REPLY_MAX_COUNT) return { ok: false, reason: "limit" };
  return { ok: true, items: [...list, { id: makeId(), text }] };
}

export function updateQuickReply(
  list: readonly QuickReplyItem[],
  id: string,
  rawText: string,
): QuickReplyMutationResult {
  const text = normalizeQuickReplyText(rawText);
  if (!text) return { ok: false, reason: "empty" };
  if (text.length > QUICK_REPLY_MAX_LENGTH) return { ok: false, reason: "too-long" };
  const index = list.findIndex((item) => item.id === id);
  if (index < 0) return { ok: false, reason: "not-found" };
  const next = list.map((item) => (item.id === id ? { ...item, text } : item));
  return { ok: true, items: next };
}

export function removeQuickReply(list: readonly QuickReplyItem[], id: string): QuickReplyItem[] {
  return list.filter((item) => item.id !== id);
}

export function moveQuickReply(
  list: readonly QuickReplyItem[],
  id: string,
  direction: "up" | "down",
): QuickReplyItem[] {
  const index = list.findIndex((item) => item.id === id);
  if (index < 0) return [...list];
  const target = direction === "up" ? index - 1 : index + 1;
  if (target < 0 || target >= list.length) return [...list];
  const next = [...list];
  const [moved] = next.splice(index, 1);
  next.splice(target, 0, moved);
  return next;
}

export function insertQuickReplyAtSelection(
  existing: string,
  selection: TextSelection | null,
  replyText: string,
): { text: string; cursor: number } {
  return insertTranscriptAtSelection(existing, selection, replyText);
}

export type QuickRepliesSnapshot = {
  loaded: boolean;
  custom: readonly QuickReplyItem[] | null;
};

export function createQuickRepliesStore(options: {
  backend: QuickRepliesBackend;
  isDemo: () => boolean;
  onDemoChange?: (listener: (demo: boolean) => void) => () => void;
}) {
  const { backend, isDemo, onDemoChange } = options;
  let loaded = false;
  let realCustom: QuickReplyItem[] | null = null;
  let demoCustom: QuickReplyItem[] | null | undefined = undefined;
  let snapshot: QuickRepliesSnapshot = { loaded: false, custom: null };
  let queue: Promise<void> = Promise.resolve();
  let loadPromise: Promise<void> | null = null;
  const listeners = new Set<() => void>();

  function currentCustom(): QuickReplyItem[] | null {
    if (isDemo()) {
      return demoCustom === undefined ? null : demoCustom;
    }
    return realCustom;
  }

  function emit() {
    snapshot = { loaded: isDemo() ? true : loaded, custom: currentCustom() };
    for (const listener of listeners) listener();
  }

  function serialize<T>(work: () => Promise<T>): Promise<T> {
    const run = queue.then(work, work);
    queue = run.then(() => undefined, () => undefined);
    return run;
  }

  onDemoChange?.(() => {
    demoCustom = undefined;
    emit();
  });

  return {
    snapshot: (): QuickRepliesSnapshot => snapshot,

    subscribe(listener: () => void): () => void {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },

    load(): Promise<void> {
      if (loadPromise) return loadPromise;
      loadPromise = serialize(async () => {
        try {
          const raw = await backend.read();
          if (raw) {
            const parsed = JSON.parse(raw);
            realCustom = parseStoredQuickReplies(parsed);
          } else {
            realCustom = null;
          }
        } catch {
          realCustom = null;
        }
        loaded = true;
        emit();
      });
      return loadPromise;
    },

    async save(items: readonly QuickReplyItem[]): Promise<void> {
      const next = items.map((item) => ({ id: item.id, text: item.text }));
      if (isDemo()) {
        demoCustom = next;
        emit();
        return;
      }
      realCustom = next;
      loaded = true;
      emit();
      await serialize(async () => {
        try {
          await backend.write(JSON.stringify({ version: 1, items: next }));
        } catch {
          return;
        }
      });
    },

    async reset(): Promise<void> {
      if (isDemo()) {
        demoCustom = null;
        emit();
        return;
      }
      realCustom = null;
      loaded = true;
      emit();
      await serialize(async () => {
        try {
          await backend.remove();
        } catch {
          return;
        }
      });
    },

    flush(): Promise<void> {
      return queue;
    },
  };
}
