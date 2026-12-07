import type { CommonText } from "../../i18n/sections/common";
import { formatAgo } from "../../components/list/formatAgo.ts";
import { readArchiveNote } from "./archiveNote.ts";
import { createTodoId } from "./normalize.ts";
import { isDateString } from "./schedule.ts";
import type { TodoArchive, TodoNote } from "./types";

const MAX_NOTE_TITLE_CHARS = 120;

function normalizeTitle(raw: unknown): string | undefined {
  if (typeof raw !== "string") return undefined;
  const trimmed = raw.replace(/\s+/g, " ").trim();
  if (!trimmed) return undefined;
  return [...trimmed].slice(0, MAX_NOTE_TITLE_CHARS).join("");
}

export function normalizeTodoNoteItem(raw: Partial<TodoNote> | null | undefined, now = Date.now()): TodoNote | null {
  if (!raw || typeof raw !== "object") return null;
  const id = typeof raw.id === "string" && raw.id.trim() ? raw.id.trim() : createTodoId();
  const title = normalizeTitle(raw.title);
  const content = typeof raw.content === "string" ? raw.content : "";
  const createdAt = typeof raw.createdAt === "number" && Number.isFinite(raw.createdAt) && raw.createdAt > 0 ? raw.createdAt : now;
  const modifiedAt = typeof raw.modifiedAt === "number" && Number.isFinite(raw.modifiedAt) && raw.modifiedAt > 0 ? raw.modifiedAt : createdAt;
  const dailyDate = isDateString(raw.dailyDate) ? raw.dailyDate : undefined;
  return {
    id,
    ...(title ? { title } : {}),
    content,
    ...(raw.pinned ? { pinned: true } : {}),
    createdAt,
    modifiedAt,
    ...(dailyDate ? { dailyDate } : {}),
    ...(typeof raw.updatedAt === "string" && raw.updatedAt ? { updatedAt: raw.updatedAt } : {}),
    ...(typeof raw.deviceId === "string" && raw.deviceId ? { deviceId: raw.deviceId } : {}),
  };
}

export function normalizeTodoNotes(items: readonly Partial<TodoNote>[] | null | undefined): TodoNote[] {
  if (!Array.isArray(items)) return [];
  const seen = new Set<string>();
  const normalized: TodoNote[] = [];
  for (const item of items) {
    const note = normalizeTodoNoteItem(item);
    if (!note || seen.has(note.id)) continue;
    seen.add(note.id);
    normalized.push(note);
  }
  return normalized;
}

export function parseTodoNotes(stored: string | null): TodoNote[] {
  if (!stored) return [];
  try {
    const parsed = JSON.parse(stored) as unknown;
    return Array.isArray(parsed) ? normalizeTodoNotes(parsed as Partial<TodoNote>[]) : [];
  } catch {
    return [];
  }
}

export function sortTodoNotes(notes: readonly TodoNote[]): TodoNote[] {
  return [...notes].sort((left, right) => {
    const pinDiff = Number(Boolean(right.pinned)) - Number(Boolean(left.pinned));
    if (pinDiff !== 0) return pinDiff;
    if (right.modifiedAt !== left.modifiedAt) return right.modifiedAt - left.modifiedAt;
    if (right.createdAt !== left.createdAt) return right.createdAt - left.createdAt;
    return left.id.localeCompare(right.id);
  });
}

function stripLeadingMarker(line: string) {
  return line.replace(/^(?:#{1,6}\s+|[-*+•]\s+|\d+[.)、]\s+)/u, "").trim();
}

export function cleanGeneratedTitle(raw: string): string {
  const first = raw
    .replace(/\r\n/g, "\n")
    .split("\n")
    .map((line) => line.trim())
    .find(Boolean) ?? "";
  const unquoted = first.replace(/^["'“”‘’「」『』《》【】]+|["'“”‘’「」『』《》【】]+$/gu, "").trim();
  const stripped = stripLeadingMarker(unquoted)
    .replace(/[。.!！?？:：;；]+$/u, "")
    .replace(/\s+/g, " ")
    .trim();
  return [...stripped].slice(0, 40).join("");
}

export function readNoteSummary(content: string | null | undefined, explicitTitle?: string | null) {
  const { body, imageCount, hasNote } = readArchiveNote(content);
  const lines = body
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
  const customTitle = normalizeTitle(explicitTitle);
  if (customTitle) {
    return {
      title: customTitle,
      preview: lines.map(stripLeadingMarker).filter(Boolean).join(" · "),
      body,
      imageCount,
      hasContent: true,
    };
  }
  const firstLine = lines[0] ? stripLeadingMarker(lines[0]) || lines[0] : "";
  return {
    title: firstLine,
    preview: lines.slice(1).map(stripLeadingMarker).filter(Boolean).join(" · "),
    body,
    imageCount,
    hasContent: hasNote,
  };
}

export function updateTodoNoteTitle(notes: readonly TodoNote[], id: string, rawTitle: string, now = Date.now()): TodoNote[] {
  const nextTitle = normalizeTitle(rawTitle);
  let changed = false;
  const next = notes.map((note) => {
    if (note.id !== id) return note;
    if ((note.title ?? undefined) === nextTitle) return note;
    changed = true;
    if (!nextTitle) {
      const rest = { ...note };
      delete rest.title;
      return { ...rest, modifiedAt: now };
    }
    return { ...note, title: nextTitle, modifiedAt: now };
  });
  return changed ? next : [...notes];
}

export function createTodoNote(
  content = "",
  now = Date.now(),
  id = createTodoId(),
  pinned = false,
  dailyDate?: string,
): TodoNote {
  return {
    id,
    content,
    ...(pinned ? { pinned: true } : {}),
    createdAt: now,
    modifiedAt: now,
    ...(isDateString(dailyDate) ? { dailyDate } : {}),
  };
}

export function dailyNoteIdForDate(date: string): string {
  return `daily-${date}`;
}

export function findDailyNote(notes: readonly TodoNote[], date: string): TodoNote | undefined {
  if (!isDateString(date)) return undefined;
  const dailyId = dailyNoteIdForDate(date);
  const legacyId = `legacy-daily-${date}`;
  return (
    notes.find((note) => note.dailyDate === date) ??
    notes.find((note) => note.id === dailyId || note.id === legacyId)
  );
}

export function syncDailyNoteIntoNotes(
  notes: readonly TodoNote[],
  date: string,
  content: string,
  options?: { now?: number; noteTemplate?: string },
): TodoNote[] {
  if (!isDateString(date)) return [...notes];
  const now = options?.now ?? Date.now();
  const templateTrimmed = (options?.noteTemplate ?? "").trim();
  const existing = findDailyNote(notes, date);
  if (existing) {
    if (existing.content === content && existing.dailyDate === date) return [...notes];
    return notes.map((note) =>
      note.id === existing.id ? { ...note, content, dailyDate: date, modifiedAt: now } : note,
    );
  }
  const trimmed = content.trim();
  if (!trimmed || trimmed === templateTrimmed) return [...notes];
  return [createTodoNote(content, now, dailyNoteIdForDate(date), false, date), ...notes];
}

export function projectDailyNoteFromNotes(
  previousNotes: readonly TodoNote[],
  nextNotes: readonly TodoNote[],
  date: string,
  currentDailyNote: string,
): string | null {
  if (!isDateString(date)) return null;
  const nextDaily = findDailyNote(nextNotes, date);
  if (nextDaily) {
    return nextDaily.content !== currentDailyNote ? nextDaily.content : null;
  }
  if (findDailyNote(previousNotes, date) && currentDailyNote !== "") {
    return "";
  }
  return null;
}

export function updateTodoNoteContent(notes: readonly TodoNote[], id: string, content: string, now = Date.now()): TodoNote[] {
  let changed = false;
  const next = notes.map((note) => {
    if (note.id !== id || note.content === content) return note;
    changed = true;
    return { ...note, content, modifiedAt: now };
  });
  return changed ? next : [...notes];
}

export function toggleTodoNotePin(notes: readonly TodoNote[], id: string): TodoNote[] {
  let changed = false;
  const next = notes.map((note) => {
    if (note.id !== id) return note;
    changed = true;
    if (note.pinned) {
      const rest = { ...note };
      delete rest.pinned;
      return rest;
    }
    return { ...note, pinned: true };
  });
  return changed ? next : [...notes];
}

export function deleteTodoNote(notes: readonly TodoNote[], id: string): TodoNote[] {
  return notes.filter((note) => note.id !== id);
}

function archiveTimestamp(archive: TodoArchive, fallback: number) {
  if (typeof archive.savedAt === "number" && Number.isFinite(archive.savedAt) && archive.savedAt > 0) {
    return archive.savedAt;
  }
  const parsed = Date.parse(`${archive.date}T12:00:00`);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : fallback;
}

export function seedNotesFromLegacy({
  notes,
  dailyNote,
  currentDate,
  archives,
  noteTemplate = "",
  now = Date.now(),
}: {
  notes: readonly TodoNote[];
  dailyNote: string;
  currentDate: string;
  archives: readonly TodoArchive[];
  noteTemplate?: string;
  now?: number;
}): TodoNote[] {
  if (notes.length > 0) return [...notes];
  const templateTrimmed = noteTemplate.trim();
  const meaningful = (text: string) => {
    const trimmed = text.trim();
    return trimmed.length > 0 && trimmed !== templateTrimmed;
  };
  const seeded: TodoNote[] = [];
  if (meaningful(dailyNote)) {
    seeded.push(createTodoNote(dailyNote, now, `legacy-daily-${currentDate}`, false, currentDate));
  }
  const orderedArchives = [...archives].sort((left, right) => right.date.localeCompare(left.date));
  for (const archive of orderedArchives) {
    if (!meaningful(archive.dailyNote)) continue;
    const timestamp = archiveTimestamp(archive, now);
    seeded.push(createTodoNote(archive.dailyNote, timestamp, `legacy-archive-${archive.date}`, false, archive.date));
  }
  return sortTodoNotes(seeded);
}

export function formatNoteTime(timestamp: number, now: number, text: CommonText["ago"]): string {
  return formatAgo(timestamp, now, text);
}
