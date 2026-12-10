import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "../../../i18n";
import { visibilityInterval } from "../../../lib/useVisibilityInterval";
import { getAgentUsage, getAntigravityUsage, getCodexUsage, type AgentUsage } from "../api";
import { sendNoticePush } from "../push/sendPush";
import { useAgentPushSettings } from "../push/useAgentPushSettings";
import { quotaAlertText, type QuotaAgent, type WindowAlert } from "../quotaAlerts";
import { playAgentSound } from "../sounds/player";
import { useAgentSoundSettings } from "../sounds/useAgentSoundSettings";
import type { AgentUsages } from "../usage";
import type { OfficialResetEvent } from "./api";
import { loadFiredCreditReminders, saveFiredCreditReminders, takeExpiringCreditAlerts } from "./creditAdvisor";
import { officialResetText } from "./model";
import { useOfficialResetSettings } from "./useOfficialResetSettings";
import {
  confirmWindowReset,
  loadWindowSubs,
  QUOTA_RESET_SUBS_EVENT,
  QUOTA_RESET_SUBS_KEY,
  saveWindowSubs,
  takeDueWindowSubs,
  toggleWindowSub,
  type QuotaWindowSub,
} from "./windowSubs";

const SUB_POLL_MS = 15_000;

export function useWindowResetSubs(): [
  QuotaWindowSub[],
  (target: { agent: QuotaAgent; window: string; resetsAt: number }) => void,
] {
  const [subs, setSubs] = useState<QuotaWindowSub[]>(loadWindowSubs);

  useEffect(() => {
    const sync = () => setSubs(loadWindowSubs());
    const onStorage = (event: StorageEvent) => {
      if (event.key === null || event.key === QUOTA_RESET_SUBS_KEY) sync();
    };
    window.addEventListener("storage", onStorage);
    window.addEventListener(QUOTA_RESET_SUBS_EVENT, sync);
    return () => {
      window.removeEventListener("storage", onStorage);
      window.removeEventListener(QUOTA_RESET_SUBS_EVENT, sync);
    };
  }, []);

  const toggle = useCallback((target: { agent: QuotaAgent; window: string; resetsAt: number }) => {
    const next = toggleWindowSub(loadWindowSubs(), target, Date.now());
    saveWindowSubs(next);
    setSubs(next);
    window.dispatchEvent(new CustomEvent(QUOTA_RESET_SUBS_EVENT));
  }, []);

  return [subs, toggle];
}

async function fetchProviderUsage(agent: QuotaAgent, askCodexOpenai: boolean): Promise<AgentUsage | null> {
  try {
    if (agent === "claude") return await getAgentUsage();
    if (agent === "codex") return await getCodexUsage({ askOpenai: askCodexOpenai, refresh: true });
    return await getAntigravityUsage(true);
  } catch {
    return null;
  }
}

export function usePersonalResetAlerts({
  enabled,
  usages,
  hiddenProviders,
  quiet,
  onWindowAlert,
  onCreditEvent,
}: {
  enabled: boolean;
  usages: AgentUsages;
  hiddenProviders: readonly string[];
  quiet: boolean;
  onWindowAlert: (alert: WindowAlert) => void;
  onCreditEvent: (event: OfficialResetEvent) => void;
}) {
  const [subs] = useWindowResetSubs();
  const [resetSettings] = useOfficialResetSettings();
  const [push] = useAgentPushSettings();
  const [sounds] = useAgentSoundSettings();
  const t = useTranslation();
  const latest = useRef({ resetSettings, push, sounds, t, hiddenProviders, quiet, onWindowAlert, onCreditEvent });
  useLayoutEffect(() => {
    latest.current = { resetSettings, push, sounds, t, hiddenProviders, quiet, onWindowAlert, onCreditEvent };
  });

  const hasSubs = subs.length > 0;
  useEffect(() => {
    if (!enabled || !hasSubs) return;
    let cancelled = false;
    let running = false;

    const tick = async () => {
      if (running || cancelled) return;
      const now = Date.now();
      const { due, remaining } = takeDueWindowSubs(loadWindowSubs(), now);
      if (due.length === 0) return;
      running = true;
      try {
        saveWindowSubs(remaining);
        window.dispatchEvent(new CustomEvent(QUOTA_RESET_SUBS_EVENT));
        const current = latest.current;
        const providers = [...new Set(due.map((item) => item.agent))];
        const fetched = new Map<QuotaAgent, AgentUsage | null>();
        await Promise.all(
          providers.map(async (agent) => {
            fetched.set(agent, await fetchProviderUsage(agent, current.resetSettings.codexOfficialUsage));
          }),
        );
        if (cancelled) return;
        const checkedAt = Date.now();
        for (const sub of due) {
          const status = confirmWindowReset(sub, fetched.get(sub.agent) ?? null, checkedAt);
          const alert: WindowAlert = {
            kind: "reset",
            agent: sub.agent,
            window: sub.window,
            used: 0,
            resetsAt: sub.resetsAt,
            estimated: status === "estimated",
          };
          if (!current.quiet) playAgentSound("quotaReset", current.sounds);
          current.onWindowAlert(alert);
          if (current.push.enabled && current.push.events.quotaReset) {
            const { label } = quotaAlertText(alert, current.t.agent.quota, current.t.agent.officialReset);
            sendNoticePush(label, label, current.push, {
              immediate: current.resetSettings.pushImmediately,
            }).catch((error: unknown) => console.error("Failed to push subscribed window reset", error));
          }
        }
      } finally {
        running = false;
      }
    };

    void tick();
    const stop = visibilityInterval(() => void tick(), SUB_POLL_MS);
    return () => {
      cancelled = true;
      stop();
    };
  }, [enabled, hasSubs]);

  useEffect(() => {
    if (!enabled || usages.readAt <= 0) return;
    const current = latest.current;
    const fired = new Set(loadFiredCreditReminders());
    const { events, nextFiredIds } = takeExpiringCreditAlerts(usages, fired, current.hiddenProviders, usages.readAt);
    if (events.length === 0) return;
    saveFiredCreditReminders(nextFiredIds);
    if (!current.quiet) playAgentSound("quotaReset", current.sounds);
    current.onCreditEvent(events[0]);
    if (current.push.enabled && (current.push.events.officialReset || current.push.events.quotaReset)) {
      for (const item of events.slice(0, 3)) {
        const formatted = officialResetText(item, current.t.agent.officialReset, usages.readAt);
        sendNoticePush(formatted.title, formatted.body, current.push, {
          immediate: current.resetSettings.pushImmediately,
        }).catch((error: unknown) => console.error("Failed to push personal reset credit alert", error));
      }
    }
  }, [enabled, usages]);
}
