import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { emptyQuotaState, takeBudgetAlerts, takeQuotaAlerts, type Budgets, type QuotaAlert } from "./quotaAlerts";
import { playAgentSound } from "./sounds/player";
import { useAgentSoundSettings } from "./sounds/useAgentSoundSettings";
import type { AgentUsages } from "./usage";

export const QUOTA_ALERT_MS = 4000;

const NO_BUDGETS: Budgets = { day: 0, week: 0 };

export function useQuotaAlert(usages: AgentUsages, percent: number, { quiet, canPopUp, budgets = NO_BUDGETS }: { quiet: boolean; canPopUp: boolean; budgets?: Budgets }): QuotaAlert | null {
  const [alert, setAlert] = useState<QuotaAlert | null>(null);
  const [sounds] = useAgentSoundSettings();
  const stateRef = useRef(emptyQuotaState());
  const latest = useRef({ percent, quiet, canPopUp, sounds, budgets });
  useLayoutEffect(() => {
    latest.current = { percent, quiet, canPopUp, sounds, budgets };
  });

  useEffect(() => {
    const { percent: level, quiet: silent, canPopUp: canShow, sounds: soundSettings, budgets: limits } = latest.current;
    const alerts: QuotaAlert[] = [...takeBudgetAlerts(stateRef.current, usages.cost, limits, canShow), ...takeQuotaAlerts(stateRef.current, usages, level, usages.readAt)];
    const newest = alerts.find((item) => item.kind !== "reset") ?? alerts[0];
    if (!newest) return;
    if (!silent) playAgentSound(newest.kind === "reset" ? "quotaReset" : "quotaLow", soundSettings);
    if (canShow) setAlert(newest);
  }, [usages, canPopUp]);

  useEffect(() => {
    if (!canPopUp) setAlert(null);
  }, [canPopUp]);

  useEffect(() => {
    if (!alert) return;
    const timer = window.setTimeout(() => setAlert(null), QUOTA_ALERT_MS);
    return () => window.clearTimeout(timer);
  }, [alert]);

  return alert;
}
