import { useEffect } from "react";
import { listenIslandRevealRequested } from "./api";

const neverBusy = () => false;

export function useIdleTuck(
  enabled: boolean,
  seconds: number,
  isTucked: boolean,
  view: string,
  onTuck: () => void,
  isBusy: () => boolean = neverBusy,
) {
  useEffect(() => {
    if (!enabled || isTucked) return;
    let timer: number | undefined;
    let pointerDown = false;
    let composing = false;
    const reset = () => {
      window.clearTimeout(timer);
      if (!pointerDown && !composing && !document.hidden) {
        timer = window.setTimeout(() => (isBusy() ? reset() : onTuck()), seconds * 1_000);
      }
    };
    const startPointer = () => { pointerDown = true; reset(); };
    const endPointer = () => { pointerDown = false; reset(); };
    const startComposition = () => { composing = true; reset(); };
    const endComposition = () => { composing = false; reset(); };
    const blur = () => { pointerDown = false; composing = false; reset(); };
    const events = ["pointermove", "keydown", "wheel", "input", "focusin", "focus", "visibilitychange"];
    events.forEach((event) => window.addEventListener(event, reset, true));
    window.addEventListener("pointerdown", startPointer, true);
    window.addEventListener("pointerup", endPointer, true);
    window.addEventListener("pointercancel", endPointer, true);
    window.addEventListener("compositionstart", startComposition, true);
    window.addEventListener("compositionend", endComposition, true);
    window.addEventListener("blur", blur);
    reset();
    return () => {
      window.clearTimeout(timer);
      events.forEach((event) => window.removeEventListener(event, reset, true));
      window.removeEventListener("pointerdown", startPointer, true);
      window.removeEventListener("pointerup", endPointer, true);
      window.removeEventListener("pointercancel", endPointer, true);
      window.removeEventListener("compositionstart", startComposition, true);
      window.removeEventListener("compositionend", endComposition, true);
      window.removeEventListener("blur", blur);
    };
  }, [enabled, isBusy, isTucked, onTuck, seconds, view]);
}

export function useRevealOnRequest(onReveal: () => void) {
  useEffect(() => {
    let didCancel = false;
    let unlisten: (() => void) | null = null;
    void listenIslandRevealRequested(() => onReveal())
      .then((next) => {
        if (didCancel) next();
        else unlisten = next;
      })
      .catch((error: unknown) => console.error("Failed to listen for island reveal requests", error));
    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, [onReveal]);
}

export function useRevealOnMessage(hasPreview: boolean, isTucked: boolean, onReveal: () => void) {
  useEffect(() => {
    if (hasPreview && isTucked) onReveal();
  }, [hasPreview, isTucked, onReveal]);
}
