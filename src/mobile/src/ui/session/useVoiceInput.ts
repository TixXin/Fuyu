import { useCallback, useEffect, useRef, useState } from "react";
import { AccessibilityInfo, AppState, Linking } from "react-native";
import { useLang, useText } from "../../i18n/useText.ts";
import {
  getSpeechModule,
  grantCloudSpeechConsent,
  isVoiceAvailable,
  requestSpeechAccess,
  triggerVoiceHaptic,
  voiceErrorTextKey,
} from "./speechNative.ts";
import {
  classifyVoiceError,
  composeTranscript,
  createVoiceState,
  defaultVoiceLocale,
  MAX_VOICE_DURATION_MS,
  PROCESSING_TIMEOUT_MS,
  reduceVoice,
  toggleVoiceLocale,
  type VoiceEffect,
  type VoiceEvent,
  type VoiceLocale,
  type VoiceState,
} from "./voiceMachine.ts";

type Params = {
  sessionKey: string;
  disabled: boolean;
  onInsertText: (text: string) => void;
};

export function useVoiceInput({ sessionKey, disabled, onInsertText }: Params) {
  const appLang = useLang();
  const t = useText();
  const available = isVoiceAvailable();
  const [state, setState] = useState<VoiceState>(() => createVoiceState(defaultVoiceLocale(appLang)));
  const [screenReader, setScreenReader] = useState(false);
  const [consentRunId, setConsentRunId] = useState<number | null>(null);
  const stateRef = useRef(state);
  stateRef.current = state;
  const manualLocaleRef = useRef(false);
  const onInsertRef = useRef(onInsertText);
  onInsertRef.current = onInsertText;
  const tRef = useRef(t);
  tRef.current = t;
  const startedAtRef = useRef(0);
  const limitTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const processTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const cancelTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const dispatchRef = useRef<(event: VoiceEvent) => void>(() => undefined);

  const clearTimers = useCallback(() => {
    if (limitTimerRef.current) clearTimeout(limitTimerRef.current);
    if (processTimerRef.current) clearTimeout(processTimerRef.current);
    if (cancelTimerRef.current) clearTimeout(cancelTimerRef.current);
    limitTimerRef.current = null;
    processTimerRef.current = null;
    cancelTimerRef.current = null;
  }, []);

  const runAccess = useCallback(async (runId: number, locale: VoiceLocale) => {
    const result = await requestSpeechAccess(locale);
    if (stateRef.current.runId !== runId || stateRef.current.phase !== "requesting") return;
    if (result.status === "ready") dispatchRef.current({ type: "ACCESS_GRANTED", runId, onDevice: result.onDevice });
    else if (result.status === "needs-consent") setConsentRunId(runId);
    else dispatchRef.current({ type: "ACCESS_FAILED", runId, error: result.error });
  }, []);

  const runEffect = useCallback(
    (effect: VoiceEffect) => {
      const mod = getSpeechModule();
      switch (effect.type) {
        case "requestAccess":
          void runAccess(effect.runId, effect.locale);
          break;
        case "startRecognition":
          if (!mod) return;
          clearTimers();
          startedAtRef.current = Date.now();
          limitTimerRef.current = setTimeout(() => {
            dispatchRef.current({ type: "DURATION_LIMIT", runId: effect.runId });
          }, MAX_VOICE_DURATION_MS);
          try {
            mod.start({
              lang: effect.locale,
              interimResults: true,
              continuous: true,
              addsPunctuation: true,
              requiresOnDeviceRecognition: effect.onDevice,
              volumeChangeEventOptions: { enabled: true, intervalMillis: 120 },
              androidAudioFocus: true,
              iosTaskHint: "dictation",
            });
          } catch {
            dispatchRef.current({ type: "ERROR", runId: effect.runId, error: "unknown" });
          }
          break;
        case "stopRecognition":
          if (limitTimerRef.current) clearTimeout(limitTimerRef.current);
          limitTimerRef.current = null;
          processTimerRef.current = setTimeout(() => {
            dispatchRef.current({ type: "PROCESSING_TIMEOUT", runId: effect.runId });
          }, PROCESSING_TIMEOUT_MS);
          try {
            mod?.stop();
          } catch {
            dispatchRef.current({ type: "PROCESSING_TIMEOUT", runId: effect.runId });
          }
          break;
        case "abortRecognition":
          clearTimers();
          try {
            mod?.abort();
          } catch {
            return;
          }
          break;
        case "commitText":
          clearTimers();
          onInsertRef.current(effect.text);
          break;
        case "haptic":
          triggerVoiceHaptic(effect.kind);
          break;
        case "announce": {
          const translate = tRef.current;
          if (effect.kind === "started") AccessibilityInfo.announceForAccessibility(translate("voiceAnnounceStarted"));
          else if (effect.kind === "stopped") AccessibilityInfo.announceForAccessibility(translate("voiceAnnounceStopped"));
          else if (effect.kind === "cancelled") AccessibilityInfo.announceForAccessibility(translate("voiceAnnounceCancelled"));
          else if (effect.kind === "error" && effect.error) {
            const preserved = stateRef.current.preservedText.length > 0;
            AccessibilityInfo.announceForAccessibility(translate(voiceErrorTextKey(effect.error, preserved)));
          }
          break;
        }
      }
    },
    [clearTimers, runAccess],
  );

  const dispatch = useCallback(
    (event: VoiceEvent) => {
      const { state: next, effects } = reduceVoice(stateRef.current, event);
      stateRef.current = next;
      setState(next);
      if (next.phase !== "requesting") setConsentRunId(null);
      if (next.phase === "idle" || next.phase === "error") clearTimers();
      if (next.phase === "cancelled") {
        clearTimers();
        cancelTimerRef.current = setTimeout(() => dispatchRef.current({ type: "DISMISS" }), 1600);
      }
      for (const effect of effects) runEffect(effect);
    },
    [clearTimers, runEffect],
  );
  dispatchRef.current = dispatch;

  useEffect(() => {
    let alive = true;
    AccessibilityInfo.isScreenReaderEnabled()
      .then((value) => {
        if (alive) setScreenReader(value);
      })
      .catch(() => undefined);
    const sub = AccessibilityInfo.addEventListener("screenReaderChanged", setScreenReader);
    return () => {
      alive = false;
      sub.remove();
    };
  }, []);

  useEffect(() => {
    if (!manualLocaleRef.current) dispatch({ type: "SET_LOCALE", locale: defaultVoiceLocale(appLang) });
  }, [appLang, dispatch]);

  useEffect(() => {
    manualLocaleRef.current = false;
    setConsentRunId(null);
    dispatch({ type: "LEAVE" });
    dispatch({ type: "SET_LOCALE", locale: defaultVoiceLocale(appLang) });
  }, [sessionKey, appLang, dispatch]);

  useEffect(() => {
    if (!disabled) return;
    setConsentRunId(null);
    dispatch({ type: "LEAVE" });
  }, [disabled, dispatch]);

  useEffect(() => {
    return () => {
      clearTimers();
      const phase = stateRef.current.phase;
      if (phase === "listening" || phase === "processing") {
        try {
          getSpeechModule()?.abort();
        } catch {
          return;
        }
      }
    };
  }, [clearTimers]);

  useEffect(() => {
    const mod = getSpeechModule();
    if (!mod) return undefined;
    const subResult = mod.addListener("result", (event) => {
      const transcript = event?.results?.[0]?.transcript ?? "";
      dispatch({ type: "RESULT", runId: stateRef.current.runId, transcript, isFinal: Boolean(event?.isFinal) });
    });
    const subVolume = mod.addListener("volumechange", (event) => {
      if (typeof event?.value === "number") dispatch({ type: "VOLUME", runId: stateRef.current.runId, value: event.value });
    });
    const subEnd = mod.addListener("end", () => dispatch({ type: "END", runId: stateRef.current.runId }));
    const subNoMatch = mod.addListener("nomatch", () => dispatch({ type: "ERROR", runId: stateRef.current.runId, error: "no-speech" }));
    const subError = mod.addListener("error", (event) => {
      if (event?.error === "aborted") return;
      const elapsed = startedAtRef.current ? Date.now() - startedAtRef.current : 0;
      dispatch({ type: "ERROR", runId: stateRef.current.runId, error: classifyVoiceError(event?.error, event?.message, elapsed) });
    });
    return () => {
      subResult.remove();
      subVolume.remove();
      subEnd.remove();
      subNoMatch.remove();
      subError.remove();
    };
  }, [dispatch]);

  useEffect(() => {
    const sub = AppState.addEventListener("change", (next) => {
      const phase = stateRef.current.phase;
      if (next === "background") {
        setConsentRunId(null);
        dispatch({ type: "INTERRUPT" });
      } else if (next === "inactive" && (phase === "listening" || phase === "processing")) {
        dispatch({ type: "INTERRUPT" });
      }
    });
    return () => sub.remove();
  }, [dispatch]);

  const onPressIn = useCallback(() => {
    if (available && !disabled) dispatch({ type: "PRESS_IN", now: Date.now(), screenReader });
  }, [available, disabled, dispatch, screenReader]);

  const onPressOut = useCallback(() => dispatch({ type: "PRESS_OUT", now: Date.now() }), [dispatch]);
  const onSlideMove = useCallback((dy: number) => dispatch({ type: "SLIDE_MOVE", dy }), [dispatch]);

  const onTapToggle = useCallback(() => {
    if (available && !disabled) dispatch({ type: "TAP_TOGGLE", now: Date.now() });
  }, [available, disabled, dispatch]);

  const onCancel = useCallback(() => {
    setConsentRunId(null);
    dispatch({ type: "CANCEL" });
  }, [dispatch]);

  const onDismissError = useCallback(() => dispatch({ type: "DISMISS" }), [dispatch]);
  const onOpenSettings = useCallback(() => {
    void Linking.openSettings().catch(() => undefined);
  }, []);

  const onToggleLocale = useCallback(() => {
    const current = stateRef.current;
    const nextLocale = toggleVoiceLocale(current.locale);
    manualLocaleRef.current = true;
    if (current.phase === "listening") {
      const partial = composeTranscript(current.finalSegments, current.interimText);
      if (partial) onInsertRef.current(partial);
      dispatch({ type: "LEAVE" });
      dispatch({ type: "SET_LOCALE", locale: nextLocale });
      dispatch({ type: "TAP_TOGGLE", now: Date.now() });
      return;
    }
    dispatch({ type: "SET_LOCALE", locale: nextLocale });
  }, [dispatch]);

  const onAcceptConsent = useCallback(() => {
    const runId = consentRunId;
    setConsentRunId(null);
    if (runId === null) return;
    void grantCloudSpeechConsent().then(() => dispatchRef.current({ type: "ACCESS_GRANTED", runId, onDevice: false }));
  }, [consentRunId]);

  const onDeclineConsent = useCallback(() => {
    const runId = consentRunId;
    setConsentRunId(null);
    if (runId !== null) dispatch({ type: "ACCESS_DECLINED", runId });
  }, [consentRunId, dispatch]);

  return {
    available,
    state,
    liveText: composeTranscript(state.finalSegments, state.interimText),
    screenReader,
    consentVisible: consentRunId !== null,
    onPressIn,
    onPressOut,
    onSlideMove,
    onTapToggle,
    onCancel,
    onToggleLocale,
    onDismissError,
    onOpenSettings,
    onAcceptConsent,
    onDeclineConsent,
  };
}
