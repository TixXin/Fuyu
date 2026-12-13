import { useCallback, useEffect, useState } from "react";
import type { QuotaAgent } from "../quotaAlerts";
import { getQuotaResetSubs, listenQuotaResetSubsChanged, setQuotaResetSubs } from "./api";
import {
  loadWindowSubs,
  normalizeWindowSubs,
  QUOTA_RESET_SUBS_EVENT,
  QUOTA_RESET_SUBS_KEY,
  saveWindowSubs,
  toggleWindowSub,
  type QuotaWindowSub,
} from "./windowSubs";

export function useWindowResetSubs(): [
  QuotaWindowSub[],
  (target: { agent: QuotaAgent; window: string; resetsAt: number }) => void,
] {
  const [subs, setSubs] = useState<QuotaWindowSub[]>(loadWindowSubs);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    const syncLocal = () => {
      if (active) setSubs(loadWindowSubs());
    };
    const applyRemote = (incoming: QuotaWindowSub[]) => {
      const normalized = normalizeWindowSubs(incoming);
      saveWindowSubs(normalized);
      if (active) setSubs(normalized);
    };
    void getQuotaResetSubs()
      .then((remote) => {
        if (!active) return;
        const normalized = normalizeWindowSubs(remote);
        const local = loadWindowSubs();
        if (normalized.length > 0) {
          applyRemote(normalized);
        } else if (local.length > 0) {
          void setQuotaResetSubs(local).catch(() => undefined);
        }
      })
      .catch(() => undefined);
    void listenQuotaResetSubsChanged((next) => applyRemote(next))
      .then((stop) => {
        if (active) unlisten = stop;
        else stop();
      })
      .catch(() => undefined);
    const onStorage = (event: StorageEvent) => {
      if (event.key === null || event.key === QUOTA_RESET_SUBS_KEY) syncLocal();
    };
    window.addEventListener("storage", onStorage);
    window.addEventListener(QUOTA_RESET_SUBS_EVENT, syncLocal);
    return () => {
      active = false;
      unlisten?.();
      window.removeEventListener("storage", onStorage);
      window.removeEventListener(QUOTA_RESET_SUBS_EVENT, syncLocal);
    };
  }, []);

  const toggle = useCallback((target: { agent: QuotaAgent; window: string; resetsAt: number }) => {
    const next = toggleWindowSub(loadWindowSubs(), target, Date.now());
    saveWindowSubs(next);
    setSubs(next);
    window.dispatchEvent(new CustomEvent(QUOTA_RESET_SUBS_EVENT));
    void setQuotaResetSubs(next).catch(() => undefined);
  }, []);

  return [subs, toggle];
}
