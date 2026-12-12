import { Bot } from "lucide-react";
import { NoticeSourceRow } from "../../components/settings/NoticeSourceRow";
import { useTranslation } from "../../i18n";
import type { NoticeSourceProps } from "../plugin-kernel/settingsSlots";
import { useAgentPushSettings } from "./push/useAgentPushSettings";
import { useAgentSoundSettings } from "./sounds/useAgentSoundSettings";

export function AgentNoticeSource({ settings, onShowPage }: NoticeSourceProps) {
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
  return (
    <NoticeSourceRow
      source="agents"
      icon={Bot}
      name={text.name}
      hint={text.hint}
      island={count > 0 ? text.island(count) : ""}
      sound={{ id: "notice-source-agents-sound", checked: sounds.enabled, onChange: (enabled) => setSounds((current) => ({ ...current, enabled })) }}
      phone={{ id: "notice-source-agents-phone", checked: push.enabled, onChange: (enabled) => setPush((current) => ({ ...current, enabled })) }}
      onOpen={() => onShowPage("agentAlerts")}
    />
  );
}
