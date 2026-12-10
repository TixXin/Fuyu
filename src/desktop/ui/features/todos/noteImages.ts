import {
  composeTodoNote,
  extractOcrTodoFields,
  formatNoteImage,
  MAX_OCR_TITLE_CHARS,
  noteImagePaths,
  stripNoteImages,
} from "./host/ocrTodoText.mjs";

export { composeTodoNote, extractOcrTodoFields, formatNoteImage, MAX_OCR_TITLE_CHARS, noteImagePaths, stripNoteImages };

const IMAGE_EXTENSIONS = new Set(["png", "jpg", "jpeg", "webp", "gif", "bmp"]);
const IMAGE_MIMES = new Set(["image/png", "image/jpeg", "image/webp", "image/gif", "image/bmp"]);

export const MAX_TODO_IMAGE_BYTES = 25 * 1024 * 1024;
export const ACCEPTED_TODO_IMAGE_TYPES = "image/png,image/jpeg,image/webp,image/gif,image/bmp";

export type SplitImageTaskSpec = {
  title: string;
  note: string;
  createdAt: number;
};

export type TodoImageReferenceSources = {
  todos?: readonly { note?: string }[];
  scheduled?: readonly { note?: string }[];
  dailyNote?: string;
  notes?: readonly { id?: string; content: string }[];
  archives?: readonly { date: string; todos: readonly { note?: string }[]; dailyNote: string; savedToDisk?: boolean; filePath?: string }[];
};

export function isAcceptedTodoImage(file: { name?: string; type?: string }): boolean {
  const mime = file.type?.toLowerCase().trim() ?? "";
  if (mime && IMAGE_MIMES.has(mime)) return true;
  const name = file.name?.trim() ?? "";
  const dot = name.lastIndexOf(".");
  if (dot < 0) return false;
  return IMAGE_EXTENSIONS.has(name.slice(dot + 1).toLowerCase());
}

export function applyOcrToComposerDraft({
  draft,
  draftNote,
  ocrText,
  fallbackTitle,
}: {
  draft: string;
  draftNote: string;
  ocrText: string | null | undefined;
  fallbackTitle: string;
}): { draft: string; draftNote: string } {
  const { title: ocrTitle, note: ocrNote } = extractOcrTodoFields(ocrText);
  const prefixMatch = /^(#[^\s#]+\s+)?$/u.exec(draft.trimStart());
  if (prefixMatch) {
    const chosen = ocrTitle || fallbackTitle.trim();
    const nextDraft = chosen ? `${prefixMatch[1] ?? ""}${chosen}` : draft;
    const nextNote = [draftNote.trim(), ocrNote].filter(Boolean).join(" · ");
    return { draft: nextDraft, draftNote: nextNote };
  }
  const extra = ocrNote || ocrTitle;
  const trimmedNote = draftNote.trim();
  const nextNote = extra && !trimmedNote.includes(extra) ? [trimmedNote, extra].filter(Boolean).join(" · ") : trimmedNote;
  return { draft, draftNote: nextNote };
}

export function defaultImageTodoTitle(prefix: string, now = new Date()): string {
  const hours = String(now.getHours()).padStart(2, "0");
  const minutes = String(now.getMinutes()).padStart(2, "0");
  return `${prefix} ${hours}:${minutes}`;
}

export function composerProjectPrefix(draft: string): string {
  return /^(#[^\s#]+\s+)/u.exec(draft.trimStart())?.[1] ?? "";
}

export function composerFallbackTitle(
  draft: string,
  firstImage: { text?: string | null; lastModified: number } | undefined,
  fallbackPrefix: string,
): string | undefined {
  if (!firstImage) return undefined;
  const trimmed = draft.trim();
  const onlyProject = /^#[^\s#]+$/u.exec(trimmed);
  if (trimmed && !onlyProject) return undefined;
  const chosen = extractOcrTodoFields(firstImage.text).title || defaultImageTodoTitle(fallbackPrefix, new Date(firstImage.lastModified));
  if (!chosen) return undefined;
  return onlyProject ? `${onlyProject[0]} ${chosen}` : chosen;
}

export function rebuildOcrDraftNote(draft: string, items: readonly { text?: string | null }[]): string {
  if (items.length === 0) return "";
  const titleBody = draft.trimStart().replace(/^#[^\s#]+\s+/u, "").trim();
  const parts: string[] = [];
  for (const item of items) {
    const { title, note } = extractOcrTodoFields(item.text);
    const candidate = note || (title && title !== titleBody ? title : "");
    if (candidate && !parts.includes(candidate)) parts.push(candidate);
  }
  return parts.join(" · ");
}

export function buildSplitImageTasks(
  draft: string,
  images: readonly { path: string; text?: string | null; lastModified: number }[],
  labels: { fallbackPrefix: string; imageLabel: string },
  now = Date.now(),
): SplitImageTaskSpec[] {
  if (images.length < 2) return [];
  const prefix = composerProjectPrefix(draft);
  const ordered = [...images].sort((left, right) => left.lastModified - right.lastModified);
  return ordered.map((item, index) => {
    const ocr = extractOcrTodoFields(item.text);
    const baseTitle = ocr.title || defaultImageTodoTitle(labels.fallbackPrefix, new Date(item.lastModified));
    return {
      title: `${prefix}${baseTitle}`,
      note: composeTodoNote(ocr.note, [item.path], labels.imageLabel),
      createdAt: now + index,
    };
  });
}

export function removeNoteImageTag(note: string, targetPath: string): string {
  const cleanTarget = targetPath.trim();
  if (!note || !cleanTarget) return note;
  const escaped = cleanTarget.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const pattern = new RegExp(`!\\[[^\\]\\n]*\\]\\(<${escaped}>\\)`, "g");
  return note
    .replace(/\r\n/g, "\n")
    .split("\n")
    .filter((line) => {
      const had = pattern.test(line);
      pattern.lastIndex = 0;
      if (!had) return true;
      return line.replace(pattern, "").trim().length > 0;
    })
    .map((line) => {
      const leading = /^\s*/.exec(line)?.[0] ?? "";
      const body = line.slice(leading.length).replace(pattern, " ").replace(/ {2,}/g, " ").trim();
      return body ? `${leading}${body}` : "";
    })
    .join("\n")
    .trimEnd();
}

export function isExportedArchive(archive: { savedToDisk?: boolean; filePath?: string }): boolean {
  return Boolean(archive.savedToDisk || (typeof archive.filePath === "string" && archive.filePath.trim()));
}

export function collectTodoImageReferences(sources: TodoImageReferenceSources): Set<string> {
  const referenced = new Set<string>();
  const collect = (text: string | undefined) => {
    for (const path of noteImagePaths(text)) referenced.add(path);
  };
  for (const todo of sources.todos ?? []) collect(todo.note);
  for (const todo of sources.scheduled ?? []) collect(todo.note);
  collect(sources.dailyNote);
  for (const note of sources.notes ?? []) collect(note.content);
  for (const archive of sources.archives ?? []) {
    collect(archive.dailyNote);
    for (const todo of archive.todos) collect(todo.note);
  }
  return referenced;
}

export function unreferencedNoteImages(
  candidates: readonly string[],
  sources: TodoImageReferenceSources,
): string[] {
  const unique: string[] = [];
  const seen = new Set<string>();
  for (const raw of candidates) {
    const clean = raw.trim();
    if (clean && !seen.has(clean)) {
      seen.add(clean);
      unique.push(clean);
    }
  }
  if (unique.length === 0) return [];
  const referenced = collectTodoImageReferences(sources);
  return unique.filter((path) => !referenced.has(path));
}

export function droppedNoteImages(before: TodoImageReferenceSources, after: TodoImageReferenceSources): string[] {
  const candidates: string[] = [];
  const collect = (items: readonly { note?: string }[] | undefined) => {
    for (const item of items ?? []) candidates.push(...noteImagePaths(item.note));
  };
  if (before.todos !== after.todos) collect(before.todos);
  if (before.scheduled !== after.scheduled) collect(before.scheduled);
  if (before.notes !== after.notes) {
    const kept = new Set((after.notes ?? []).map((note) => note.id).filter(Boolean));
    for (const note of before.notes ?? []) {
      if (note.id && kept.has(note.id)) continue;
      candidates.push(...noteImagePaths(note.content));
    }
  }
  if (before.archives !== after.archives) {
    const kept = new Set((after.archives ?? []).map((archive) => archive.date));
    for (const archive of before.archives ?? []) {
      const removed = !kept.has(archive.date);
      if (removed && isExportedArchive(archive)) continue;
      collect(archive.todos);
      if (removed) candidates.push(...noteImagePaths(archive.dailyNote));
    }
  }
  return unreferencedNoteImages(candidates, after);
}
