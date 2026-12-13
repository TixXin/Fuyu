import { readJson, removeItem, writeJson } from "../storage.ts";
import { activePause, normalizeNoticePause, type NoticePause } from "./noticePause.ts";
import { recalledValues, type NoticeValues } from "./sourceMemory.ts";

export const NOTICE_PAUSE_KEY = "fuyu-notice-pause";
export const NOTICE_SOURCE_MEMORY_KEY = "fuyu-notice-source-memory";

export function loadNoticePause(now = Date.now()): NoticePause | null {
  return activePause(normalizeNoticePause(readJson(NOTICE_PAUSE_KEY)), now);
}

export function saveNoticePause(pause: NoticePause | null) {
  if (pause) writeJson(NOTICE_PAUSE_KEY, pause);
  else removeItem(NOTICE_PAUSE_KEY);
}

function loadMemory(): Record<string, unknown> {
  const stored = readJson(NOTICE_SOURCE_MEMORY_KEY);
  return typeof stored === "object" && stored !== null && !Array.isArray(stored) ? (stored as Record<string, unknown>) : {};
}

export function rememberNoticeSource(source: string, values: NoticeValues) {
  writeJson(NOTICE_SOURCE_MEMORY_KEY, { ...loadMemory(), [source]: values });
}

export function recallNoticeSource<T extends NoticeValues>(source: string, defaults: T): T {
  return recalledValues(loadMemory()[source], defaults);
}
