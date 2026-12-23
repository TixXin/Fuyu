import { useCallback, useEffect, useRef, useState } from "react";
import { cancelVoiceInput, getVoiceInputState, listenVoiceInputState, toggleVoiceInput, type VoiceInputState } from "./api";
import type { NativeError } from "../../i18n/nativeError";

const NOTE_MS = 2600;
const ERROR_MS = 12000;

export type VoiceInputView =
  | { kind: "recording"; startedAtMs: number }
  | { kind: "transcribing" }
  | { kind: "draft"; saving?: boolean }
  | { kind: "note"; text: string; draftBehind?: boolean }
  | { kind: "error"; error: NativeError };

function logError(error: unknown) {
  console.error("Voice input failed", error);
}

export function useVoiceInput() {
  const [view, setView] = useState<VoiceInputView | null>(null);
  const [draft, setDraft] = useState("");
  const viewRef = useRef<VoiceInputView | null>(null);
  const timer = useRef(0);
  const version = useRef(0);
  const mounted = useRef(true);
  const isDraftKept = useRef(false);

  const show = useCallback((next: VoiceInputView | null) => {
    viewRef.current = next;
    setView(next);
  }, []);

  const leaveRecording = useCallback(() => {
    show(isDraftKept.current ? { kind: "draft" } : null);
    isDraftKept.current = false;
  }, [show]);

  const dismiss = useCallback(() => {
    version.current += 1;
    window.clearTimeout(timer.current);
    leaveRecording();
  }, [leaveRecording]);

  const flash = useCallback((next: VoiceInputView, ms: number) => {
    if (!mounted.current) return;
    const at = ++version.current;
    window.clearTimeout(timer.current);
    show(next);
    timer.current = window.setTimeout(() => {
      if (mounted.current && version.current === at) leaveRecording();
    }, ms);
  }, [leaveRecording, show]);

  const apply = useCallback((state: VoiceInputState) => {
    if (state.purpose !== undefined || !mounted.current) return;
    if (state.phase === "idle") {
      if (viewRef.current?.kind === "recording" || viewRef.current?.kind === "transcribing") {
        version.current += 1;
        window.clearTimeout(timer.current);
        leaveRecording();
      }
      return;
    }
    version.current += 1;
    window.clearTimeout(timer.current);
    const current = viewRef.current;
    if ((current?.kind === "draft" && !current.saving) || (current?.kind === "note" && current.draftBehind)) isDraftKept.current = true;
    if (state.phase === "recording") show({ kind: "recording", startedAtMs: state.startedAtMs });
    else if (state.phase === "transcribing") show({ kind: "transcribing" });
    else if (state.phase === "failed") flash({ kind: "error", error: state.error }, ERROR_MS);
    else if (state.phase === "result" && state.text.trim()) {
      isDraftKept.current = false;
      setDraft(state.text);
      show({ kind: "draft" });
    } else flash({ kind: "note", text: "" }, NOTE_MS);
  }, [flash, leaveRecording, show]);

  const latestApply = useRef(apply);
  useEffect(() => { latestApply.current = apply; });

  useEffect(() => {
    mounted.current = true;
    let cancelled = false;
    let stop: (() => void) | null = null;
    void listenVoiceInputState((event) => latestApply.current(event.payload))
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch(logError);
    getVoiceInputState()
      .then((state) => { if (!cancelled && state.phase !== "idle") latestApply.current(state); })
      .catch(logError);
    return () => {
      cancelled = true;
      mounted.current = false;
      version.current += 1;
      stop?.();
      window.clearTimeout(timer.current);
    };
  }, []);

  const stamp = useCallback(() => version.current, []);
  const saving = useCallback(() => {
    if (viewRef.current?.kind === "draft") show({ kind: "draft", saving: true });
  }, [show]);
  const stop = useCallback(() => { void toggleVoiceInput().catch(logError); }, []);
  const cancel = useCallback(() => { void cancelVoiceInput().catch(logError); }, []);

  const notify = useCallback((text: string, at?: number) => {
    if (!mounted.current || (at !== undefined && at !== version.current)) return;
    flash({ kind: "note", text }, NOTE_MS);
  }, [flash]);

  const complain = useCallback((text: string, at: number) => {
    if (!mounted.current || at !== version.current) {
      logError(text);
      const current = viewRef.current;
      if (mounted.current && (!current || (current.kind === "note" && !current.draftBehind))) flash({ kind: "note", text }, ERROR_MS);
      return;
    }
    const next = ++version.current;
    window.clearTimeout(timer.current);
    show({ kind: "note", text, draftBehind: true });
    timer.current = window.setTimeout(() => {
      if (mounted.current && version.current === next) show({ kind: "draft" });
    }, NOTE_MS);
  }, [flash, show]);

  return { view, draft, setDraft, stamp, saving, dismiss, stop, cancel, notify, complain };
}

export type VoiceInputController = ReturnType<typeof useVoiceInput>;
