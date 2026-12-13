import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { AgentSessionSummary } from "./api";
import { adoptAgentSeenTurns, listenAgentSeenTurns, markAgentSessionSeen } from "./attention/api";
import { isUnseen, loadSeenTurns, markSeen, readSeenTurns, saveSeen, sessionKey, turnOf, type SeenTurns } from "./unseen";

export type UnseenSessions = {
  keys: ReadonlySet<string>;
  markSeen: (session: AgentSessionSummary) => void;
};

export function useUnseenSessions(sessions: AgentSessionSummary[], enabled: boolean): UnseenSessions {
  const [turns, setTurns] = useState<SeenTurns>(loadSeenTurns);
  const earlier = useRef(turns.seen);
  useEffect(() => saveSeen(turns.seen), [turns.seen]);

  useEffect(() => {
    let cancelled = false;
    let stop: (() => void) | undefined;
    const take = (value: unknown) => {
      const next = readSeenTurns(value);
      if (next && !cancelled) setTurns(next);
    };
    void listenAgentSeenTurns(take)
      .then((unlisten) => (cancelled ? unlisten() : (stop = unlisten)))
      .then(() => adoptAgentSeenTurns(earlier.current))
      .then(take)
      .catch((error: unknown) => console.error("Failed to read which agent sessions were looked at", error));
    return () => {
      cancelled = true;
      stop?.();
    };
  }, []);

  const keys = useMemo(
    () => new Set(enabled ? sessions.filter((session) => isUnseen(session, turns)).map(sessionKey) : []),
    [enabled, sessions, turns],
  );
  const markSessionSeen = useCallback((session: AgentSessionSummary) => {
    setTurns((current) => markSeen(current, [session]));
    void Promise.resolve(markAgentSessionSeen(sessionKey(session), turnOf(session))).catch((error: unknown) => console.error("Failed to remember a looked-at agent session", error));
  }, []);
  return useMemo(() => ({ keys, markSeen: markSessionSeen }), [keys, markSessionSeen]);
}
