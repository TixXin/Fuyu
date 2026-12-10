import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "../../i18n";
import { sendNoticePush } from "./push/sendPush";
import { useAgentPushSettings } from "./push/useAgentPushSettings";
import { emptyQuotaState, quotaAlertText, takeBudgetAlerts, takeQuotaAlerts, type Budgets, type QuotaAlert, type WindowAlert } from "./quotaAlerts";
import type { OfficialResetEvent } from "./reset-feed/api";
import { detectEarlyResets, emptyEarlyResetState } from "./reset-feed/windowSubs";
import { playAgentSound } from "./sounds/player";
import { useAgentSoundSettings } from "./sounds/useAgentSoundSettings";
import type { AgentUsages } from "./usage";

export const QUOTA_ALERT_MS = 4000;
export const OFFICIAL_RESET_ALERT_MS = 8000;

const NO_BUDGETS: Budgets = { day: 0, week: 0 };

export function useQuotaAlert(
  usages: AgentUsages,
  percent: number,
  { quiet, canPopUp, budgets = NO_BUDGETS }: { quiet: boolean; canPopUp: boolean; budgets?: Budgets },
): { alert: QuotaAlert | null; showOfficialReset: (event: OfficialResetEvent) => void; showWindowAlert: (item: WindowAlert) => void } {
  const [alert, setAlert] = useState<QuotaAlert | null>(null);
  const [sounds] = useAgentSoundSettings();
  const [push] = useAgentPushSettings();
  const t = useTranslation();
  const stateRef = useRef(emptyQuotaState());
  const earlyRef = useRef(emptyEarlyResetState());
  const latest = useRef({ percent, quiet, canPopUp, sounds, push, budgets, quotaText: t.agent.quota, officialText: t.agent.officialReset });
  useLayoutEffect(() => {
    latest.current = { percent, quiet, canPopUp, sounds, push, budgets, quotaText: t.agent.quota, officialText: t.agent.officialReset };
  });

  useEffect(() => {
    const { percent: level, quiet: silent, canPopUp: canShow, sounds: soundSettings, push: pushSettings, budgets: limits, quotaText, officialText } = latest.current;
    const quotaAlerts = takeQuotaAlerts(stateRef.current, usages, level, usages.readAt);
    const seenReset = new Set(quotaAlerts.filter((item) => item.kind === "reset").map((item) => `${item.agent}:${item.window}`));
    const earlyAlerts = level > 0
      ? detectEarlyResets(earlyRef.current, usages, usages.readAt).filter((item) => !seenReset.has(`${item.agent}:${item.window}`))
      : [];
    const alerts: QuotaAlert[] = [...takeBudgetAlerts(stateRef.current, usages.cost, limits, canShow), ...quotaAlerts, ...earlyAlerts];
    const newest = alerts.find((item) => item.kind !== "reset") ?? alerts[0];
    if (!newest) return;
    if (!silent) playAgentSound(newest.kind === "reset" ? "quotaReset" : "quotaLow", soundSettings);
    if (canShow) setAlert(newest);
    if (newest.kind === "low" && pushSettings.enabled && pushSettings.events.quotaLow) {
      const { label } = quotaAlertText(newest, quotaText, officialText);
      sendNoticePush(label, label, pushSettings).catch((error: unknown) => console.error("Failed to push quota low alert", error));
    } else if (newest.kind === "reset" && pushSettings.enabled && pushSettings.events.quotaReset) {
      const { label } = quotaAlertText(newest, quotaText, officialText);
      sendNoticePush(label, label, pushSettings).catch((error: unknown) => console.error("Failed to push quota reset alert", error));
    }
  }, [usages, canPopUp]);

  const showOfficialReset = useCallback((event: OfficialResetEvent) => {
    if (latest.current.canPopUp) {
      setAlert({ kind: "officialReset", event });
    }
  }, []);

  const showWindowAlert = useCallback((item: WindowAlert) => {
    if (latest.current.canPopUp) {
      setAlert(item);
    }
  }, []);

  useEffect(() => {
    if (!canPopUp) setAlert(null);
  }, [canPopUp]);

  useEffect(() => {
    if (!alert) return;
    const dwell = alert.kind === "officialReset" ? OFFICIAL_RESET_ALERT_MS : QUOTA_ALERT_MS;
    const timer = window.setTimeout(() => setAlert(null), dwell);
    return () => window.clearTimeout(timer);
  }, [alert]);

  return { alert, showOfficialReset, showWindowAlert };
}
