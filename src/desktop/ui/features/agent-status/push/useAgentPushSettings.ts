import { useEffect, useRef, useState } from "react";
import { storedSinceRender } from "../../../lib/storedState";
import { AGENT_PUSH_STORAGE_KEY, loadAgentPushSettings, saveAgentPushSettings, type AgentPushSettings } from "./storage";

export function useAgentPushSettings() {
  const [settings, setSettings] = useState<AgentPushSettings>(loadAgentPushSettings);
  const atRender = useRef(settings);

  useEffect(() => {
    const stored = storedSinceRender(settings, atRender.current, loadAgentPushSettings);
    if (stored) setSettings(stored);
    else saveAgentPushSettings(settings);
  }, [settings]);

  useEffect(() => {
    const syncFromOtherWindow = (event: StorageEvent) => {
      if (event.key === AGENT_PUSH_STORAGE_KEY) setSettings(loadAgentPushSettings());
    };
    window.addEventListener("storage", syncFromOtherWindow);
    return () => window.removeEventListener("storage", syncFromOtherWindow);
  }, []);

  return [settings, setSettings] as const;
}
