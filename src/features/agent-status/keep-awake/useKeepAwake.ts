import { useCallback, useEffect, useRef, useState } from "react";
import {
  EMPTY_KEEP_AWAKE,
  getKeepAwakeState,
  listenKeepAwakeChanged,
  setKeepAwakeManual,
  setKeepAwakePolicy,
  type KeepAwakeSnapshot,
} from "./api";
import { manualOptionPayload, type KeepAwakeManualOption } from "./model";

const COUNTDOWN_TICK_MS = 30_000;

export function useKeepAwakeState() {
  const [snapshot, setSnapshot] = useState<KeepAwakeSnapshot>(EMPTY_KEEP_AWAKE);
  const [now, setNow] = useState(() => Date.now());
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void getKeepAwakeState()
      .then((initial) => {
        if (active) {
          setSnapshot(initial);
          setNow(Date.now());
        }
      })
      .catch(() => {});
    void listenKeepAwakeChanged((next) => {
      if (active) {
        setSnapshot(next);
        setNow(Date.now());
      }
    }).then((stop) => {
      if (active) unlisten = stop;
      else stop();
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const hasDeadline = snapshot.manualActive && snapshot.manualExpiresAt !== null;
  useEffect(() => {
    if (!hasDeadline) return;
    const timer = window.setInterval(() => setNow(Date.now()), COUNTDOWN_TICK_MS);
    return () => window.clearInterval(timer);
  }, [hasDeadline]);

  const setManual = useCallback((option: KeepAwakeManualOption) => {
    const { enabled, durationMinutes } = manualOptionPayload(option);
    setError(null);
    void setKeepAwakeManual(enabled, durationMinutes)
      .then((next) => {
        setSnapshot(next);
        setNow(Date.now());
      })
      .catch((reason) => {
        setError(reason instanceof Error ? reason.message : String(reason));
      });
  }, []);

  return { snapshot, now, error, setManual };
}

export function useAgentKeepAwakeSync(agentActive: boolean, keepDisplay: boolean) {
  const lastRef = useRef<{ agentActive: boolean; keepDisplay: boolean } | null>(null);

  useEffect(() => {
    const prev = lastRef.current;
    if (prev && prev.agentActive === agentActive && prev.keepDisplay === keepDisplay) return;
    lastRef.current = { agentActive, keepDisplay };
    void setKeepAwakePolicy(agentActive, keepDisplay).catch(() => {});
  }, [agentActive, keepDisplay]);

  useEffect(() => () => {
    if (lastRef.current?.agentActive) {
      void setKeepAwakePolicy(false, lastRef.current.keepDisplay).catch(() => {});
    }
  }, []);
}
