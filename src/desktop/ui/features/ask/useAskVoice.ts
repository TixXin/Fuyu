import { useCallback, useEffect, useRef, useState } from "react";
import { isBuiltinEnabled, subscribeBuiltinPlugins } from "../plugin-kernel/builtinSwitches";
import { cancelAskVoice, getVoiceModelStatus, listenAskVoice, toggleAskVoice } from "./api.ts";
import { voiceViewOf, type AskVoiceView } from "./voiceView.ts";

const VOICE_PLUGIN = "voice-input";

function logError(error: unknown) {
  console.error("Quick ask voice failed", error);
}

export function useAskVoice(active: boolean, onText: (text: string) => void) {
  const [pluginOn, setPluginOn] = useState(false);
  const [installed, setInstalled] = useState(false);
  const [view, setView] = useState<AskVoiceView>(null);
  const activeRef = useRef(false);
  const session = useRef(0);
  const closes = useRef(0);
  const opening = useRef(false);
  const listening = useRef(false);
  const mayRecord = useRef(false);
  const latestText = useRef(onText);

  useEffect(() => {
    latestText.current = onText;
  }, [onText]);

  useEffect(() => subscribeBuiltinPlugins((plugins) => setPluginOn(isBuiltinEnabled(plugins, VOICE_PLUGIN, false))), []);

  useEffect(() => {
    if (!active || !pluginOn) return;
    let cancelled = false;
    getVoiceModelStatus()
      .then((status) => { if (!cancelled) setInstalled(status.installed && status.supported); })
      .catch(() => { if (!cancelled) setInstalled(false); });
    return () => {
      cancelled = true;
    };
  }, [active, pluginOn]);

  useEffect(() => {
    if (!active) return;
    activeRef.current = true;
    let cancelled = false;
    let stop: (() => void) | null = null;
    void listenAskVoice(({ payload }) => {
      if (cancelled) return;
      const next = voiceViewOf(payload);
      if (next === "ignore") return;
      if (next === null) {
        if (listening.current) {
          listening.current = false;
          mayRecord.current = false;
          setView((current) => (current?.kind === "recording" || current?.kind === "transcribing" ? null : current));
        }
        return;
      }
      opening.current = false;
      if (next === "text") {
        listening.current = false;
        mayRecord.current = false;
        setView(null);
        if (payload.phase === "result") latestText.current(payload.text.trim());
        return;
      }
      listening.current = next.kind === "recording" || next.kind === "transcribing";
      mayRecord.current = listening.current;
      setView(next);
    }).then((unlisten) => {
      if (cancelled) unlisten();
      else stop = unlisten;
    }).catch(logError);
    return () => {
      cancelled = true;
      activeRef.current = false;
      stop?.();
      session.current += 1;
      closes.current += 1;
      const shouldCancel = mayRecord.current;
      opening.current = false;
      listening.current = false;
      mayRecord.current = false;
      setView(null);
      if (shouldCancel) void cancelAskVoice().catch(logError);
    };
  }, [active]);

  const toggle = useCallback(() => {
    if (!activeRef.current || opening.current) return;
    const id = ++session.current;
    const opened = closes.current;
    if (!listening.current) opening.current = true;
    mayRecord.current = true;
    setView((current) => (current?.kind === "error" || current?.kind === "empty" ? null : current));
    void toggleAskVoice()
      .then((recording) => {
        if (session.current === id) opening.current = false;
        if (closes.current !== opened && recording !== null) void cancelAskVoice(recording).catch(logError);
      })
      .catch((error: unknown) => {
        if (session.current !== id) return;
        opening.current = false;
        listening.current = false;
        mayRecord.current = false;
        setView({ kind: "error", error });
      });
  }, []);

  return { available: pluginOn && installed, view, toggle };
}
