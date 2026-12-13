import { Bot } from "lucide-react";
import { NoticeSourceRow } from "../../components/settings/NoticeSourceRow";
import { useTranslation } from "../../i18n";
import type { NoticeSourceProps } from "../plugin-kernel/settingsSlots";
import { recallNoticeSource, rememberNoticeSource } from "../../lib/notice-pause/storage";
import { DEFAULT_SETTINGS } from "../../lib/settings/settingsDefaults";
import type { IslandSettings } from "../../lib/settings/types";
import { useAgentPushSettings } from "./push/useAgentPushSettings";
import { useAgentSoundSettings } from "./sounds/useAgentSoundSettings";

type AgentAlerts = Pick<IslandSettings, "agentAlertApproval" | "agentAlertQuestion" | "agentAlertCompleted" | "agentAlertFailed" | "agentAlertStarted" | "agentQuotaAlertPercent">;

const OFF: AgentAlerts = { agentAlertApproval: false, agentAlertQuestion: false, agentAlertCompleted: false, agentAlertFailed: false, agentAlertStarted: "off", agentQuotaAlertPercent: 0 };

const alertsOf = ({ agentAlertApproval, agentAlertQuestion, agentAlertCompleted, agentAlertFailed, agentAlertStarted, agentQuotaAlertPercent }: AgentAlerts): AgentAlerts =>
  ({ agentAlertApproval, agentAlertQuestion, agentAlertCompleted, agentAlertFailed, agentAlertStarted, agentQuotaAlertPercent });

export function AgentNoticeSource({ settings, onSettingsChange, onShowPage }: NoticeSourceProps) {
  const text = useTranslation().settings.noticeCenter.agents;
  const [sounds, setSounds] = useAgentSoundSettings();
  const [push, setPush] = useAgentPushSettings();
  const count = [
    settings.agentAlertApproval,
    settings.agentAlertQuestion,
    settings.agentAlertCompleted,
    settings.agentAlertFailed,
    settings.agentAlertStarted === "everyTurn" || settings.agentAlertStarted === "newSession",
    settings.agentQuotaAlertPercent > 0,
  ].filter(Boolean).length;
  const switchAll = (on: boolean) => {
    if (!on) rememberNoticeSource("agents", alertsOf(settings));
    onSettingsChange({ ...settings, ...(on ? recallNoticeSource("agents", alertsOf(DEFAULT_SETTINGS)) : OFF) });
  };
  return (
    <NoticeSourceRow
      source="agents"
      icon={Bot}
      name={text.name}
      hint={text.hint}
      island={count > 0 ? text.island(count) : ""}
      islandSwitch={{ id: "notice-source-agents-island", checked: count > 0, onChange: switchAll }}
      sound={{ id: "notice-source-agents-sound", checked: sounds.enabled, onChange: (enabled) => setSounds((current) => ({ ...current, enabled })) }}
      phone={{ id: "notice-source-agents-phone", checked: push.enabled, onChange: (enabled) => setPush((current) => ({ ...current, enabled })) }}
      onOpen={() => onShowPage("agentAlerts")}
    />
  );
}
