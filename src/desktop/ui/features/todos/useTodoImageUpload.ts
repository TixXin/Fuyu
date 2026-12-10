import { useCallback, useEffect, useRef, useState, type ClipboardEvent, type DragEvent } from "react";
import { useErrorText, useTranslation } from "../../i18n";
import { importTodoImage, pasteTodoClipboardImage, removeTodoImage, type ImportedTodoImage } from "./api";
import { forgetNoteImageCache, primeNoteImageCache } from "./island/TodoNoteImages";
import {
  applyOcrToComposerDraft,
  composerFallbackTitle,
  composeTodoNote,
  defaultImageTodoTitle,
  isAcceptedTodoImage,
  MAX_TODO_IMAGE_BYTES,
  noteImagePaths,
  rebuildOcrDraftNote,
} from "./noteImages.ts";

export type UploadedTodoImage = ImportedTodoImage & { lastModified: number };

export type ComposerSubmission = { title: string; fallbackTitle?: string; note?: string };

export function discardTodoImages(paths: readonly string[]) {
  for (const raw of paths) {
    const clean = raw.trim();
    if (!clean) continue;
    forgetNoteImageCache(clean);
    void removeTodoImage(clean).catch(() => undefined);
  }
}

export function pruneOverflowTodoImages(paths: readonly string[], note: string) {
  const kept = new Set(noteImagePaths(note));
  const overflow = paths.filter((path) => !kept.has(path));
  if (overflow.length > 0) discardTodoImages(overflow);
}

function clipboardImageFiles(data: DataTransfer | null): File[] {
  if (!data) return [];
  const isImg = (file: File | null, type = file?.type ?? "") => Boolean(file && (type.startsWith("image/") || isAcceptedTodoImage(file)));
  const fromItems = Array.from(data.items ?? [])
    .filter((item) => item.kind === "file")
    .map((item) => ({ file: item.getAsFile(), type: item.type }))
    .filter((entry): entry is { file: File; type: string } => isImg(entry.file, entry.type))
    .map((entry) => entry.file);
  return fromItems.length > 0 ? fromItems : Array.from(data.files ?? []).filter((file) => isImg(file));
}

function localizeImportError(raw: string, text: { imageTooLarge: string; imageUnsupported: string; imageCorrupt: string }): string {
  if (raw.includes("empty or over 25 MB")) return text.imageTooLarge;
  if (raw.includes("PNG, JPEG, WebP, GIF or BMP")) return text.imageUnsupported;
  if (raw.includes("Could not read this image")) return text.imageCorrupt;
  return raw;
}

export function useTodoImageUpload({ ocr = true, onImported }: { ocr?: boolean; onImported: (items: UploadedTodoImage[]) => void }) {
  const text = useTranslation().todoIsland;
  const errorText = useErrorText();
  const [busyCount, setBusyCount] = useState(0);
  const [dragOver, setDragOver] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const onImportedRef = useRef(onImported);
  onImportedRef.current = onImported;
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  useEffect(() => {
    if (!error) return;
    const timer = window.setTimeout(() => setError(null), 3200);
    return () => window.clearTimeout(timer);
  }, [error]);

  const uploadFiles = useCallback(
    async (rawFiles: readonly File[]) => {
      if (rawFiles.length === 0) return;
      const valid: File[] = [];
      let rejection: string | null = null;
      for (const file of rawFiles) {
        if (!isAcceptedTodoImage(file)) rejection = text.imageUnsupported;
        else if (file.size === 0 || file.size > MAX_TODO_IMAGE_BYTES) rejection = text.imageTooLarge;
        else valid.push(file);
      }
      if (rejection) setError(rejection);
      if (valid.length === 0) return;
      if (!rejection) setError(null);
      valid.sort((left, right) => (left.lastModified || 0) - (right.lastModified || 0));
      setBusyCount((count) => count + 1);
      const imported: UploadedTodoImage[] = [];
      try {
        for (const file of valid) {
          if (!mountedRef.current) break;
          const bytes = new Uint8Array(await file.arrayBuffer());
          if (!mountedRef.current) break;
          const saved = await importTodoImage(bytes, { fileName: file.name, ocr });
          if (!mountedRef.current) {
            discardTodoImages([saved.path]);
            break;
          }
          primeNoteImageCache(saved.path, saved.thumbnail);
          imported.push({ ...saved, lastModified: file.lastModified || Date.now() });
        }
        if (!mountedRef.current) {
          if (imported.length > 0) discardTodoImages(imported.map((item) => item.path));
          return;
        }
        if (imported.length > 0) onImportedRef.current(imported);
      } catch (failure) {
        if (!mountedRef.current && imported.length > 0) discardTodoImages(imported.map((item) => item.path));
        if (mountedRef.current) setError(localizeImportError(errorText(failure), text));
      } finally {
        if (mountedRef.current) setBusyCount((count) => Math.max(0, count - 1));
      }
    },
    [errorText, ocr, text],
  );

  const handlePaste = useCallback(
    (event: ClipboardEvent<HTMLInputElement | HTMLTextAreaElement>) => {
      const files = clipboardImageFiles(event.clipboardData);
      if (files.length > 0) {
        event.preventDefault();
        void uploadFiles(files);
        return;
      }
      if (event.clipboardData?.getData("text/plain")) return;
      event.preventDefault();
      setError(null);
      let showedBusy = false;
      const busyTimer = window.setTimeout(() => {
        if (!mountedRef.current) return;
        showedBusy = true;
        setBusyCount((count) => count + 1);
      }, 80);
      void pasteTodoClipboardImage({ ocr })
        .then((saved) => {
          if (!saved) return;
          if (!mountedRef.current) {
            discardTodoImages([saved.path]);
            return;
          }
          primeNoteImageCache(saved.path, saved.thumbnail);
          onImportedRef.current([{ ...saved, lastModified: Date.now() }]);
        })
        .catch((failure: unknown) => {
          if (mountedRef.current) setError(localizeImportError(errorText(failure), text));
        })
        .finally(() => {
          window.clearTimeout(busyTimer);
          if (showedBusy && mountedRef.current) setBusyCount((count) => Math.max(0, count - 1));
        });
    },
    [errorText, ocr, text, uploadFiles],
  );

  const hasFiles = (event: DragEvent<HTMLElement>) => Array.from(event.dataTransfer?.types ?? []).includes("Files");
  const onDragEnter = useCallback((event: DragEvent<HTMLElement>) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    setDragOver(true);
  }, []);
  const onDragOver = useCallback((event: DragEvent<HTMLElement>) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
    if (!dragOver) setDragOver(true);
  }, [dragOver]);
  const onDragLeave = useCallback((event: DragEvent<HTMLElement>) => {
    if (!(event.relatedTarget instanceof Node && event.currentTarget.contains(event.relatedTarget))) setDragOver(false);
  }, []);
  const onDrop = useCallback((event: DragEvent<HTMLElement>) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    setDragOver(false);
    const files = Array.from(event.dataTransfer.files ?? []);
    if (files.length > 0) void uploadFiles(files);
  }, [uploadFiles]);

  return {
    reading: busyCount > 0,
    dragOver,
    error,
    clearError: () => setError(null),
    uploadFiles,
    handlePaste,
    dragProps: { onDragEnter, onDragOver, onDragLeave, onDrop },
  };
}

export function useTodoComposerImages({
  draft,
  fallbackPrefix,
  onDraftChange,
  onAfterImport,
}: {
  draft: string;
  fallbackPrefix: string;
  onDraftChange: (value: string) => void;
  onAfterImport?: () => void;
}) {
  const [draftImages, setDraftImages] = useState<UploadedTodoImage[]>([]);
  const [draftNote, setDraftNote] = useState("");
  const draftImagesRef = useRef<UploadedTodoImage[]>([]);
  const draftRef = useRef(draft);
  draftRef.current = draft;
  const draftNoteRef = useRef(draftNote);
  draftNoteRef.current = draftNote;

  useEffect(() => {
    return () => {
      if (draftImagesRef.current.length > 0) {
        const abandoned = draftImagesRef.current.map((item) => item.path);
        draftImagesRef.current = [];
        discardTodoImages(abandoned);
      }
    };
  }, []);

  const upload = useTodoImageUpload({
    ocr: true,
    onImported: (items) => {
      let nextDraft = draftRef.current;
      let nextNote = draftNoteRef.current;
      for (const item of items) {
        const merged = applyOcrToComposerDraft({
          draft: nextDraft,
          draftNote: nextNote,
          ocrText: item.text,
          fallbackTitle: defaultImageTodoTitle(fallbackPrefix, new Date(item.lastModified)),
        });
        nextDraft = merged.draft;
        nextNote = merged.draftNote;
      }
      const seen = new Set(draftImagesRef.current.map((entry) => entry.path));
      const nextImages = [...draftImagesRef.current, ...items.filter((entry) => !seen.has(entry.path))];
      draftImagesRef.current = nextImages;
      setDraftImages(nextImages);
      setDraftNote(nextNote);
      if (nextDraft !== draftRef.current) onDraftChange(nextDraft);
      onAfterImport?.();
    },
  });

  const removeImage = (path: string) => {
    const next = draftImagesRef.current.filter((item) => item.path !== path);
    draftImagesRef.current = next;
    setDraftImages(next);
    setDraftNote(rebuildOcrDraftNote(draftRef.current, next));
    discardTodoImages([path]);
  };

  const clearImages = (discard = true) => {
    if (discard && draftImagesRef.current.length > 0) {
      const removed = draftImagesRef.current.map((item) => item.path);
      draftImagesRef.current = [];
      discardTodoImages(removed);
    } else {
      draftImagesRef.current = [];
    }
    setDraftImages([]);
    setDraftNote("");
  };

  const consumeSubmission = (imageLabel: string, add: (submission: ComposerSubmission) => boolean) => {
    const currentImages = draftImagesRef.current;
    const fallbackTitle = composerFallbackTitle(draftRef.current, currentImages[0], fallbackPrefix);
    const title = (fallbackTitle ?? draftRef.current).trim();
    if (!title) return false;
    const paths = currentImages.map((item) => item.path);
    const note = currentImages.length > 0 || draftNote.trim() ? composeTodoNote(draftNote, paths, imageLabel) : undefined;
    if (!add({ title, fallbackTitle, note })) return false;
    draftImagesRef.current = [];
    if (note) pruneOverflowTodoImages(paths, note);
    setDraftImages([]);
    setDraftNote("");
    upload.clearError();
    return true;
  };

  const splitImages = (addTasks: (images: readonly UploadedTodoImage[]) => readonly string[]) => {
    const currentImages = draftImagesRef.current;
    if (currentImages.length < 2 || upload.reading) return null;
    const saved = new Set(addTasks(currentImages));
    const left = currentImages.filter((item) => !saved.has(item.path));
    draftImagesRef.current = left;
    setDraftImages(left);
    setDraftNote(rebuildOcrDraftNote(draftRef.current, left));
    upload.clearError();
    return left.length;
  };

  return {
    draftImages,
    hasImages: () => draftImagesRef.current.length > 0,
    hasPayload: () => draftImagesRef.current.length > 0 || Boolean(draftNote.trim()),
    upload,
    removeImage,
    clearImages,
    consumeSubmission,
    splitImages,
  };
}
