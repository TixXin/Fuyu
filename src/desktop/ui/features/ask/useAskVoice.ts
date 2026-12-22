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
  const listening = useRef(false);
  const toggling = useRef<Promise<void> | null>(null);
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
    let cancelled = false;
    let stop: (() => void) | null = null;
    void listenAskVoice(({ payload }) => {
      const next = voiceViewOf(payload);
      if (next === "ignore") return;
      if (next === null) {
        if (listening.current) setView((current) => (current?.kind === "recording" || current?.kind === "transcribing" ? null : current));
        return;
      }
      if (next === "text") {
        listening.current = false;
        setView(null);
        if (payload.phase === "result") latestText.current(payload.text.trim());
        return;
      }
      listening.current = next.kind === "recording" || next.kind === "transcribing";
      setView(next);
    }).then((unlisten) => {
      if (cancelled) unlisten();
      else stop = unlisten;
    }).catch(logError);
    return () => {
      cancelled = true;
      stop?.();
      if (toggling.current) void toggling.current.then(cancelAskVoice).catch(logError);
      else if (listening.current) void cancelAskVoice().catch(logError);
      listening.current = false;
      setView(null);
    };
  }, [active]);

  const toggle = useCallback(() => {
    setView((current) => (current?.kind === "error" || current?.kind === "empty" ? null : current));
    const pending = toggleAskVoice()
      .catch((error: unknown) => setView({ kind: "error", error }))
      .finally(() => { if (toggling.current === pending) toggling.current = null; });
    toggling.current = pending;
  }, []);

  return { available: pluginOn && installed, view, toggle };
}
