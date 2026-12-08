import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "../../i18n";
import {
  addClipboardHistoryText, deleteClipboardItems, restoreClipboardItems, ignoreNextClipboardCopy, pasteClipboardText, pauseClipboardCapture, readClipboardImageOcr, readClipboardImageQr,
  resumeClipboardCapture, saveClipboardSnippet, setClipboardItemNote, setClipboardPinKey, type ClipboardCopyAs, type ClipboardHistoryItem,
} from "./api";
import type { PopupActionHandlers } from "./popupActions";
import { usePendingDelete } from "./usePendingDelete";
import { usePendingEdit } from "./usePendingEdit";

const NOTICE_MS = 2_500;

export function usePopupHandlers({ onPaste, onToggleFavorite, onEdit, onTranslateImage }: {
  onPaste: (id: string, plain: boolean, options?: { enter?: boolean; copyAs?: ClipboardCopyAs }) => void;
  onToggleFavorite: (id: string) => void;
  onEdit: () => void;
  onTranslateImage?: (id: string) => void;
}) {
  const text = useTranslation().clipboard.popup.actions;
  const [notice, setNotice] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const say = useCallback((message: string) => {
    window.clearTimeout(timer.current);
    setNotice(message);
    timer.current = window.setTimeout(() => setNotice(null), NOTICE_MS);
  }, []);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const attempt = useCallback((action: string, promise: Promise<unknown>) => {
    void promise.catch((error: unknown) => {
      console.error(`Failed to ${action}`, error);
      say(text.failed);
    });
  }, [say, text.failed]);

  const deletion = usePendingDelete(
    (ids) => attempt("delete clipboard entries", deleteClipboardItems(ids)),
    (ids) => attempt("restore clipboard entries", restoreClipboardItems(ids)),
  );
  const edits = usePendingEdit(attempt);
  const editRef = useRef(onEdit);
  editRef.current = onEdit;
  const translateRef = useRef(onTranslateImage);
  translateRef.current = onTranslateImage;

  const pasteText = useCallback((value: string, enter = false) => attempt("paste text", pasteClipboardText(value, enter)), [attempt]);

  const handlers = useMemo<PopupActionHandlers>(() => ({
    paste: (id, options = {}) => onPaste(id, options.plain ?? false, { enter: options.enter, copyAs: options.copyAs }),
    pasteText,
    readOcr: (id) =>
      attempt("read image text", readClipboardImageOcr(id).then((content) => (content.trim() ? pasteText(content) : say(text.noOcr)))),
    translateImage: onTranslateImage ? (id) => translateRef.current?.(id) : undefined,
    pasteQr: (id) =>
      attempt("read a QR code", readClipboardImageQr(id).then((content) => (content ? pasteClipboardText(content) : say(text.noQr)))),
    edit: () => editRef.current(),
    toggleFavorite: onToggleFavorite,
    saveSnippet: (item: ClipboardHistoryItem) => {
      const value = item.text ?? item.preview;
      const title = [...value.replace(/\s+/g, " ").trim()].slice(0, 20).join("");
      attempt("save a snippet", saveClipboardSnippet(null, title, value).then(() => say(text.snippetSaved)));
    },
    remove: deletion.remove,
    pause: (minutes) => attempt("pause the history", pauseClipboardCapture(minutes)),
    resume: () => attempt("resume the history", resumeClipboardCapture()),
    ignoreNext: () => attempt("skip the next copy", ignoreNextClipboardCopy()),
  }), [attempt, deletion.remove, onPaste, onToggleFavorite, onTranslateImage, pasteText, say, text.noOcr, text.noQr, text.snippetSaved]);

  const saveNote = useCallback((id: string, note: string) => attempt("save a note", setClipboardItemNote(id, note)), [attempt]);
  const saveAsNew = useCallback((value: string) => attempt("save an edit", addClipboardHistoryText(value)), [attempt]);

  const setPinKey = useCallback((id: string, key: string | null) => attempt("set a pin key", setClipboardPinKey(id, key)), [attempt]);

  return { handlers, notice, deletion, edits, saveNote, saveAsNew, pasteText, setPinKey };
}
