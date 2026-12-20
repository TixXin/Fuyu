import { useEffect, useRef, useState } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { getAgentTokenHistory, type TokenHistoryResponse } from "./token-history/api";

const REFRESH_MS = 5 * 60_000;
const SCAN_POLL_MS = 2_000;
const MAX_SCAN_POLLS = 60;

export function useAgentTokenHistory(enabled: boolean): TokenHistoryResponse | null {
  const [history, setHistory] = useState<TokenHistoryResponse | null>(null);
  const scanPolls = useRef(0);
  const scanning = history?.scanning === true;

  useEffect(() => {
    if (!enabled) {
      setHistory(null);
      scanPolls.current = 0;
      return;
    }
    let active = true;
    const load = () => {
      void getAgentTokenHistory()
        .then((next) => {
          if (!active) return;
          if (!next.scanning) scanPolls.current = 0;
          setHistory(next);
        })
        .catch((error: unknown) => {
          console.error("Failed to read agent token history", error);
        });
    };
    load();
    const stop = visibilityInterval(load, REFRESH_MS);
    return () => {
      active = false;
      stop();
    };
  }, [enabled]);

  useEffect(() => {
    if (!enabled || !scanning) return;
    let active = true;
    const poll = () => {
      if (scanPolls.current >= MAX_SCAN_POLLS) return;
      scanPolls.current += 1;
      void getAgentTokenHistory()
        .then((next) => {
          if (!active) return;
          if (!next.scanning) scanPolls.current = 0;
          setHistory(next);
        })
        .catch(() => undefined);
    };
    const stop = visibilityInterval(poll, SCAN_POLL_MS);
    return () => {
      active = false;
      stop();
    };
  }, [enabled, scanning]);

  return enabled ? history : null;
}
