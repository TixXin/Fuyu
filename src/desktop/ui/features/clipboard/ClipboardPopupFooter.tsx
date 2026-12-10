import { CornerDownLeft, Pause, TriangleAlert } from "lucide-react";
import { useTranslation } from "../../i18n";
import { dismissClipboardStorageNotice, type ClipboardCaptureStatus, type ClipboardStorageNotice } from "./api";
import { PRIMARY_KEY } from "../../lib/shortcut/shortcut";
import { openPasteboardSettings } from "../../lib/system-permissions/api";
import { usePasteboardAccess } from "./usePasteboardAccess";

export type MergeSeparator = "newline" | "space" | "comma";

const Enter = () => <CornerDownLeft size={10} strokeWidth={2.4} />;

export function pausedNow(capture: ClipboardCaptureStatus | undefined, now: number) {
  return Boolean(capture?.paused && !(capture.pausedUntil && now >= capture.pausedUntil));
}

export function ClipboardPauseBar({ capture, now, onResume }: { capture?: ClipboardCaptureStatus; now: number; onResume: () => void }) {
  const text = useTranslation().clipboard.popup.actions;
  const paused = pausedNow(capture, now);
  if (!paused && !capture?.ignoreNext) return null;
  const label = !paused
    ? text.ignoringNext
    : capture?.pausedUntil
      ? text.pausedUntil(Math.max(1, Math.ceil((capture.pausedUntil - now) / 60_000)))
      : text.pausedOpen;
  return (
    <div className="clipboard-popup__pausebar" role="status">
      <Pause size={12} strokeWidth={2.4} aria-hidden="true" />
      <span>{label}</span>
      <button type="button" tabIndex={-1} onClick={onResume}>{text.resumeNow}</button>
    </div>
  );
}

export function ClipboardReadDeniedBar() {
  const text = useTranslation().clipboardPrivacy;
  if (usePasteboardAccess() !== "deny") return null;
  const open = () => void openPasteboardSettings().catch((error: unknown) => console.error("Failed to open the clipboard privacy settings", error));
  return (
    <div className="clipboard-popup__pausebar" role="status">
      <Pause size={12} strokeWidth={2.4} aria-hidden="true" />
      <span>{text.readDenied}</span>
      <button type="button" tabIndex={-1} onClick={open}>{text.openPasteboardSettings}</button>
    </div>
  );
}

function ClipboardStorageBar({ notice }: { notice?: ClipboardStorageNotice }) {
  const text = useTranslation().clipboard.popup;
  if (!notice) return null;
  const dismiss = () => void dismissClipboardStorageNotice().catch((error: unknown) => console.error("Failed to dismiss the clipboard storage notice", error));
  return (
    <div className="clipboard-popup__pausebar" role="alert">
      <TriangleAlert size={12} strokeWidth={2.4} aria-hidden="true" />
      <span>{text.storageRecovered(notice.brokenFile, notice.restored)}</span>
      <button type="button" tabIndex={-1} onClick={dismiss}>{text.storageDismiss}</button>
    </div>
  );
}

export function ClipboardStatusBars({ capture, now, onResume, storage }: { capture?: ClipboardCaptureStatus; now: number; onResume: () => void; storage?: ClipboardStorageNotice }) {
  return (
    <>
      <ClipboardStorageBar notice={storage} />
      <ClipboardPauseBar capture={capture} now={now} onResume={onResume} />
      <ClipboardReadDeniedBar />
    </>
  );
}

export function ClipboardPopupFooter({ onSnippets, wide, deleted, edited = false, onUndo, notice, capture, now, onToggleRecord }: {
  onSnippets: boolean;
  wide: boolean;
  deleted: string | null;
  edited?: boolean;
  onUndo: () => void;
  notice: string | null;
  capture?: ClipboardCaptureStatus;
  now: number;
  onToggleRecord: () => void;
}) {
  const t = useTranslation();
  const popup = t.clipboard.popup;
  const text = popup.actions;
  if (deleted !== null || edited) {
    return (
      <footer className="clipboard-popup__hint clipboard-popup__hint--toast" role="status">
        <span className="clipboard-popup__toast-text">{deleted !== null ? text.deleted(deleted) : text.editSaved}</span>
        <button type="button" tabIndex={-1} className="clipboard-popup__hint-end clipboard-popup__undo" onClick={onUndo}>
          <kbd>{PRIMARY_KEY} Z</kbd>{text.undo}
        </button>
      </footer>
    );
  }
  const paused = pausedNow(capture, now);
  return (
    <footer className="clipboard-popup__hint">
      {notice ? (
        <span className="clipboard-popup__toast-text" role="status">{notice}</span>
      ) : (
        <>
          <span><kbd><Enter /></kbd>{popup.paste}</span>
          {!onSnippets && wide && <span><kbd>⇧<Enter /></kbd>{popup.plain}</span>}
          <span><kbd>{PRIMARY_KEY} K</kbd>{text.more}</span>
          {!onSnippets && !wide && <span><kbd>{text.spaceKey}</kbd>{text.preview}</span>}
          {!onSnippets && wide && <span><kbd>{PRIMARY_KEY}</kbd>{popup.pickSequence}</span>}
        </>
      )}
      <button
        type="button"
        tabIndex={-1}
        className={`clipboard-popup__hint-end clipboard-popup__record${paused ? " clipboard-popup__record--off" : ""}`}
        aria-pressed={!paused}
        onClick={onToggleRecord}
      >
        <i aria-hidden="true" />{paused ? text.paused : text.recording}
      </button>
      <span><kbd>Esc</kbd></span>
    </footer>
  );
}
