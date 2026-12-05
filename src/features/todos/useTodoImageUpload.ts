import { useCallback, useEffect, useRef, useState, type ClipboardEvent, type DragEvent } from "react";
import { useErrorText, useTranslation } from "../../i18n";
import { importTodoImage, pasteTodoClipboardImage, removeTodoImage, type ImportedTodoImage } from "./api";
import { forgetNoteImageCache, primeNoteImageCache } from "./island/TodoNoteImages";
import { isAcceptedTodoImage, MAX_TODO_IMAGE_BYTES } from "./noteImages.ts";

export type UploadedTodoImage = ImportedTodoImage & {
  lastModified: number;
};

export function discardTodoImages(paths: readonly string[]) {
  for (const raw of paths) {
    const clean = raw.trim();
    if (!clean) continue;
    forgetNoteImageCache(clean);
    void removeTodoImage(clean).catch(() => undefined);
  }
}

function clipboardImageFiles(data: DataTransfer | null): File[] {
  if (!data) return [];
  const found: File[] = [];
  if (data.items && data.items.length > 0) {
    for (const item of Array.from(data.items)) {
      if (item.kind !== "file") continue;
      const file = item.getAsFile();
      if (file && (item.type.startsWith("image/") || isAcceptedTodoImage(file))) {
        found.push(file);
      }
    }
  }
  if (found.length > 0) return found;
  return Array.from(data.files ?? []).filter((file) => file.type.startsWith("image/") || isAcceptedTodoImage(file));
}

function localizeImportError(
  raw: string,
  text: { imageTooLarge: string; imageUnsupported: string; imageCorrupt: string },
): string {
  if (raw.includes("empty or over 25 MB")) return text.imageTooLarge;
  if (raw.includes("PNG, JPEG, WebP, GIF or BMP")) return text.imageUnsupported;
  if (raw.includes("Could not read this image")) return text.imageCorrupt;
  return raw;
}

export function useTodoImageUpload({
  ocr = true,
  onImported,
}: {
  ocr?: boolean;
  onImported: (items: UploadedTodoImage[]) => void;
}) {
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
        if (!isAcceptedTodoImage(file)) {
          rejection = text.imageUnsupported;
          continue;
        }
        if (file.size === 0 || file.size > MAX_TODO_IMAGE_BYTES) {
          rejection = text.imageTooLarge;
          continue;
        }
        valid.push(file);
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
        if (imported.length > 0) {
          onImportedRef.current(imported);
        }
      } catch (failure) {
        if (!mountedRef.current && imported.length > 0) {
          discardTodoImages(imported.map((item) => item.path));
        }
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
      const plainText = event.clipboardData?.getData("text/plain") ?? "";
      if (plainText) return;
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

  const hasFilePayload = (event: DragEvent<HTMLElement>) => Array.from(event.dataTransfer?.types ?? []).includes("Files");

  const onDragEnter = useCallback((event: DragEvent<HTMLElement>) => {
    if (!hasFilePayload(event)) return;
    event.preventDefault();
    setDragOver(true);
  }, []);

  const onDragOver = useCallback((event: DragEvent<HTMLElement>) => {
    if (!hasFilePayload(event)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
    if (!dragOver) setDragOver(true);
  }, [dragOver]);

  const onDragLeave = useCallback((event: DragEvent<HTMLElement>) => {
    if (event.currentTarget.contains(event.relatedTarget as Node | null)) return;
    setDragOver(false);
  }, []);

  const onDrop = useCallback(
    (event: DragEvent<HTMLElement>) => {
      if (!hasFilePayload(event)) return;
      event.preventDefault();
      setDragOver(false);
      const files = Array.from(event.dataTransfer.files ?? []);
      if (files.length > 0) void uploadFiles(files);
    },
    [uploadFiles],
  );

  return {
    reading: busyCount > 0,
    dragOver,
    error,
    clearError: () => setError(null),
    uploadFiles,
    handlePaste,
    dragProps: {
      onDragEnter,
      onDragOver,
      onDragLeave,
      onDrop,
    },
  };
}
