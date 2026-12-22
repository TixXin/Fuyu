import { useEffect, type Dispatch, type SetStateAction } from "react";
import { listenEscapeConfirm, reportScreenshotUnsaved } from "../../features/screenshot/api";
import { isMacOS } from "../../lib/platform";
import { getErrorMessage } from "../../utils/error";

export function useUnsavedEscape(sessionId: number | undefined, unsaved: boolean, setNotice: Dispatch<SetStateAction<string | null>>, prompt: (saveKey: string) => string) {
  useEffect(() => {
    if (sessionId === undefined) return;
    void reportScreenshotUnsaved(sessionId, unsaved).catch((error: unknown) => console.error("Failed to report unsaved annotations", getErrorMessage(error)));
  }, [sessionId, unsaved]);

  useEffect(() => {
    if (sessionId === undefined) return;
    let cancelled = false;
    let stop: (() => void) | null = null;
    listenEscapeConfirm((event) => {
      if (event.payload === sessionId) setNotice(prompt(isMacOS ? "⌘S" : "Ctrl+S"));
    })
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch((error: unknown) => console.error("Failed to listen for the Esc confirmation", getErrorMessage(error)));
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [sessionId, setNotice, prompt]);
}
