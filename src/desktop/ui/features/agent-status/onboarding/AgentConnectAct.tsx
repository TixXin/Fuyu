import { ActHeading } from "../../../components/onboarding/ActHeading";
import { AgentProviderSwitches } from "../AgentProviderSwitches";
import { AgentRemoteHostsSettings } from "../AgentRemoteHostsSettings";
import { AgentReplyMarkerSettings } from "../AgentReplyMarkerSettings";
import { useAgentStatusSettings } from "../useAgentStatusSettings";
import type { IslandSettings } from "../../../lib/settings/types";
import { useTranslation } from "../../../i18n";

export function AgentConnectAct({ settings, onSettingsChange }: { settings: IslandSettings; onSettingsChange: (settings: IslandSettings) => void }) {
  const text = useTranslation().onboarding.agentConnect;
  const agentStatus = useAgentStatusSettings();

  return (
    <>
      <ActHeading title={text.title} lead={text.lead} />
      <h2 className="onboarding__step">{text.remote}</h2>
      <AgentRemoteHostsSettings />
      <h2 className="onboarding__step">{text.agents}</h2>
      <AgentProviderSwitches settings={settings} onSettingsChange={onSettingsChange} {...agentStatus} />
      <h2 className="onboarding__step">{text.marker}</h2>
      <AgentReplyMarkerSettings />
    </>
  );
}
