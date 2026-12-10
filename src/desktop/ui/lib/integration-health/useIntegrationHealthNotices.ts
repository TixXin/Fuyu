import { useEffect, useRef } from "react";
import { useTranslation } from "../../i18n";
import type { IslandNotice, IslandNoticeAction } from "../island-notices/service";
import { evaluateIntegrationNotices, type IntegrationHealthEntry } from "./health";
import { loadDismissedIntegrationNotices, saveDismissedIntegrationNotices } from "./storage";

const NOTICE_DURATION_MS = 8_000;
const ACTION_PREFIX = "integration-health:open:";

type NoticeService = {
  notify(params: IslandNotice): Promise<{ shown: boolean }>;
  on(event: "action", listener: (payload: IslandNoticeAction) => void): () => void;
};

export function useIntegrationHealthNotices({
  pluginId,
  section,
  entries,
  notices,
  onOpenSettings,
  enabled = true,
}: {
  pluginId: string;
  section: string;
  entries: readonly IntegrationHealthEntry[];
  notices: NoticeService;
  onOpenSettings: () => void;
  enabled?: boolean;
}) {
  const text = useTranslation().settings.integrationHealth;
  const openActionId = `${ACTION_PREFIX}${section}`;
  const openSettingsRef = useRef(onOpenSettings);
  openSettingsRef.current = onOpenSettings;
  const textRef = useRef(text);
  textRef.current = text;

  useEffect(() => {
    if (!enabled) return;
    return notices.on("action", (payload) => {
      if (payload.pluginId === pluginId && payload.action === openActionId) {
        openSettingsRef.current();
      }
    });
  }, [enabled, notices, openActionId, pluginId]);

  useEffect(() => {
    if (!enabled || entries.length === 0) return;
    const dismissed = loadDismissedIntegrationNotices();
    const { toNotify, nextDismissed, changed } = evaluateIntegrationNotices(entries, Date.now(), dismissed);
    if (changed) saveDismissedIntegrationNotices(nextDismissed);
    for (const item of toNotify) {
      const labels = textRef.current;
      const statusLabel = labels.status[item.health.status];
      const failures = Math.max(1, item.health.consecutiveFailures);
      void notices.notify({
        pluginId,
        pluginName: null,
        title: labels.noticeTitle(item.label),
        body: labels.noticeBody(statusLabel, failures),
        durationMs: NOTICE_DURATION_MS,
        actions: [{ id: openActionId, title: labels.openSettings }],
      }).catch(() => undefined);
    }
  }, [enabled, entries, notices, openActionId, pluginId]);
}
