import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { anyScreenshotUnsaved, listenEscapeConfirm, reportScreenshotUnsaved } from "../../features/screenshot/api";
import { getErrorMessage } from "../../utils/error";
import { ESCAPE_PROMPT_MS, escapeStep } from "./escapePrompt";

export function useUnsavedEscape(sessionId: number | undefined, longActive: boolean, hasMarks: boolean) {
  const unsaved = hasMarks && !longActive;
  const [asking, setAsking] = useState(false);
  const askedAtRef = useRef<number | null>(null);
  const timerRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const nowRef = useRef({ sessionId, longActive, unsaved });

  useLayoutEffect(() => {
    nowRef.current = { sessionId, longActive, unsaved };
  }, [sessionId, longActive, unsaved]);

  const clear = useCallback(() => {
    clearTimeout(timerRef.current);
    askedAtRef.current = null;
    setAsking(false);
  }, []);

  const ask = useCallback(() => {
    clearTimeout(timerRef.current);
    askedAtRef.current = performance.now();
    setAsking(true);
    timerRef.current = setTimeout(clear, ESCAPE_PROMPT_MS);
  }, [clear]);

  useEffect(() => clear, [sessionId, unsaved, clear]);

  useEffect(() => {
    if (sessionId === undefined) return;
    void reportScreenshotUnsaved(sessionId, unsaved).catch((error: unknown) => console.error("Failed to report unsaved annotations", getErrorMessage(error)));
  }, [sessionId, unsaved]);

  useEffect(() => {
    if (sessionId === undefined) return;
    let cancelled = false;
    let stop: (() => void) | null = null;
    listenEscapeConfirm((event) => {
      if (event.payload === sessionId) ask();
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
  }, [sessionId, ask]);

  const confirmQuit = useCallback(async (event: KeyboardEvent) => {
    const pressedAt = performance.now();
    const anyUnsaved = unsaved || (sessionId !== undefined && await anyScreenshotUnsaved(sessionId).catch((error: unknown) => {
      console.error("Failed to read unsaved annotations", getErrorMessage(error));
      return true;
    }));
    if (nowRef.current.sessionId !== sessionId || nowRef.current.longActive) return false;
    const step = escapeStep(anyUnsaved || nowRef.current.unsaved, event.repeat, askedAtRef.current, pressedAt);
    if (step === "ask") ask();
    return step === "quit";
  }, [sessionId, unsaved, ask]);

  return { asking, confirmQuit };
}
