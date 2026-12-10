import { useCallback, useEffect, useState } from "react";
import { readJson, writeJson } from "../../../lib/storage.ts";
import { normalizeCallers, withCaller, withoutCaller, type AgentAsk, type AgentAskCaller } from "./askModel.ts";

export const AGENT_ASK_CALLERS_STORAGE_KEY = "fuyu-agent-ask-callers";
const CHANGED_HERE = "fuyu-agent-ask-callers-changed";

export function loadAskCallers(): AgentAskCaller[] {
  return normalizeCallers(readJson(AGENT_ASK_CALLERS_STORAGE_KEY));
}

function save(callers: AgentAskCaller[]) {
  writeJson(AGENT_ASK_CALLERS_STORAGE_KEY, callers);
  window.dispatchEvent(new Event(CHANGED_HERE));
}

export function useAskCallers() {
  const [callers, setCallers] = useState<AgentAskCaller[]>(loadAskCallers);

  useEffect(() => {
    const syncFromOtherWindow = (event: StorageEvent) => {
      if (event.key === AGENT_ASK_CALLERS_STORAGE_KEY) setCallers(loadAskCallers());
    };
    const syncHere = () => setCallers(loadAskCallers());
    window.addEventListener("storage", syncFromOtherWindow);
    window.addEventListener(CHANGED_HERE, syncHere);
    return () => {
      window.removeEventListener("storage", syncFromOtherWindow);
      window.removeEventListener(CHANGED_HERE, syncHere);
    };
  }, []);

  const allow = useCallback((ask: AgentAsk) => {
    save(withCaller(loadAskCallers(), ask, Date.now()));
  }, []);

  const revoke = useCallback((key: string) => {
    save(withoutCaller(loadAskCallers(), key));
  }, []);

  return { callers, allow, revoke };
}
