import { useEffect, useRef, useState } from "react";
import { AGENT_APPROVAL_STORAGE_KEY, loadAgentApprovalSettings, saveAgentApprovalSettings, type AgentApprovalSettings } from "./storage";

const CHANGED_HERE = "fuyu-agent-approval-changed";

export function useAgentApprovalSettings() {
  const [settings, setSettings] = useState<AgentApprovalSettings>(loadAgentApprovalSettings);
  const self = useRef({});

  useEffect(() => {
    saveAgentApprovalSettings(settings);
    window.dispatchEvent(new CustomEvent(CHANGED_HERE, { detail: self.current }));
  }, [settings]);

  useEffect(() => {
    const reload = () => {
      const stored = loadAgentApprovalSettings();
      setSettings((current) => (current.onIsland === stored.onIsland && current.whenInFront === stored.whenInFront ? current : stored));
    };
    const syncFromOtherWindow = (event: StorageEvent) => {
      if (event.key === AGENT_APPROVAL_STORAGE_KEY) reload();
    };
    const syncFromThisWindow = (event: Event) => {
      if ((event as CustomEvent).detail !== self.current) reload();
    };
    window.addEventListener("storage", syncFromOtherWindow);
    window.addEventListener(CHANGED_HERE, syncFromThisWindow);
    return () => {
      window.removeEventListener("storage", syncFromOtherWindow);
      window.removeEventListener(CHANGED_HERE, syncFromThisWindow);
    };
  }, []);

  return [settings, setSettings] as const;
}
