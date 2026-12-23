import { useEffect } from "react";
import { X } from "lucide-react";
import { useTranslation } from "../../i18n";
import { openSettingsWindow } from "../settings/api";
import "./DesktopWidgetRemovedToast.css";

const TOAST_MS = 5000;

export type RemovedWidgetNotice = { id: number; name: string; undo: () => void };

export function DesktopWidgetRemovedToast({
  notice,
  onDismiss,
}: {
  notice: RemovedWidgetNotice | null;
  onDismiss: () => void;
}) {
  const copy = useTranslation().desktopWidgets.canvas;

  useEffect(() => {
    if (!notice) return undefined;
    const timer = window.setTimeout(onDismiss, TOAST_MS);
    return () => window.clearTimeout(timer);
  }, [notice, onDismiss]);

  if (!notice) return null;

  return (
    <div
      className="desktop-widgets-toast"
      role="status"
      aria-live="polite"
      data-fuyu-hit-overlay=""
      data-desktop-widgets-toast="removed"
      onClick={(event) => event.stopPropagation()}
    >
      <span className="desktop-widgets-toast__text">{copy.removedNotice(notice.name)}</span>
      <button
        type="button"
        className="desktop-widgets-toast__action"
        data-action="toast-undo"
        onClick={() => {
          onDismiss();
          notice.undo();
        }}
      >
        {copy.undoRemoveAction}
      </button>
      <button
        type="button"
        className="desktop-widgets-toast__action"
        data-action="toast-open-settings"
        onClick={() => {
          onDismiss();
          openSettingsWindow("appearance");
        }}
      >
        {copy.openSettingsAction}
      </button>
      <button
        type="button"
        className="desktop-widgets-toast__close"
        data-action="toast-dismiss"
        aria-label={copy.dismissNotice}
        onClick={onDismiss}
      >
        <X size={13} strokeWidth={2.2} aria-hidden="true" />
      </button>
    </div>
  );
}
