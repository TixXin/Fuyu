import { useEffect, useState } from "react";
import { panelInterval } from "../../components/island-widget/panelAwake";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { useTranslation } from "../../i18n";
import type { AgentSessionSummary } from "./api";
import { durationParts, isActivePhase, turnElapsedMs } from "./sessionList";

export function SessionElapsed({ session, always = false }: { session: AgentSessionSummary; always?: boolean }) {
  const t = useTranslation();
  const active = isActivePhase(session.phase);
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    if (!active) return;
    return (always ? visibilityInterval : panelInterval)(() => setNow(Date.now()), 1000);
  }, [active, always]);

  const elapsed = turnElapsedMs(session, now);
  if (elapsed === null) return null;
  const duration = t.agent.sessions.duration(durationParts(elapsed));
  return (
    <span className="agent-session__elapsed">
      {active ? t.agent.sessions.elapsedRunning(duration) : t.agent.sessions.elapsedDone(duration)}
    </span>
  );
}
