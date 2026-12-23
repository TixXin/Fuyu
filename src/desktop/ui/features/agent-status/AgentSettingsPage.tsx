import { SettingsChoice } from "../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { AgentHooksOptions } from "./AgentHooksOptions";
import { AgentKeepAwakeSettings } from "./AgentKeepAwakeSettings";
import { AgentMobileNewSessionSettings } from "./AgentMobileNewSessionSettings";
import { AgentProviderSwitches } from "./AgentProviderSwitches";
import { AgentCostSettings } from "./AgentCostSettings";
import { AgentUsagePageSettings } from "./AgentUsagePageSettings";
import { WorkbuddyBalanceSettings } from "./credits/WorkbuddyBalanceSettings";
import { useAgentStatusSettings } from "./useAgentStatusSettings";
import type { AgentTitleMode, IslandSettings } from "../../lib/settings/types";
import { useTranslation } from "../../i18n";
import { SlotView } from "../plugin-kernel/SlotView";
import { settingsSections } from "../plugin-kernel/settingsSlots";
import { IslandPlacementRow } from "../plugin-kernel/IslandPlacementRow";

type AgentSectionProps = {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
};

function SessionTitleSection({ settings, onSettingsChange }: AgentSectionProps) {
  const text = useTranslation().settings.agent;

  return (
    <>
      <SettingsGroup title={text.lightSectionTitle} hint={text.lightSectionHint}>
        <IslandPlacementRow item="status-light" />
      </SettingsGroup>
      <SettingsGroup title={text.sessionTitleSection}>
        <SettingsToggleRow
          title={text.sessionTitle}
          hint={text.sessionTitleHint}
          checked={settings.agentTitleEnabled}
          onChange={(agentTitleEnabled) => onSettingsChange({ ...settings, agentTitleEnabled })}
        />
        {settings.agentTitleEnabled && (
          <SettingsRow
            indent
            title={text.titleMode}
            hint={text.titleModeHint}
            control={
              <SettingsChoice<AgentTitleMode>
                value={settings.agentTitleMode}
                ariaLabel={text.titleMode}
                options={[
                  { value: "changes", label: text.titleModeOptions.changes },
                  { value: "running", label: text.titleModeOptions.running },
                ]}
                onChange={(agentTitleMode) => onSettingsChange({ ...settings, agentTitleMode })}
              />
            }
          />
        )}
      </SettingsGroup>
    </>
  );
}

function HooksAndProvidersSection({ settings, onSettingsChange }: AgentSectionProps) {
  const agentStatus = useAgentStatusSettings();
  return (
    <>
      <AgentProviderSwitches settings={settings} onSettingsChange={onSettingsChange} {...agentStatus} />
      <AgentHooksOptions settings={settings} onSettingsChange={onSettingsChange} {...agentStatus} />
    </>
  );
}

export type AgentTab = "agents" | "agentAppearance" | "agentRings";

const sections = settingsSections<AgentSectionProps, AgentTab>();

sections.add({ id: "agents.hooks", category: "agents", order: 10, component: HooksAndProvidersSection });
sections.add({ id: "agents.keep-awake", category: "agents", order: 25, component: AgentKeepAwakeSettings });
sections.add({ id: "agents.mobile-new-session", category: "agents", order: 30, component: AgentMobileNewSessionSettings });
sections.add({ id: "agentAppearance.session-title", category: "agentAppearance", order: 20, component: SessionTitleSection });
sections.add({ id: "agentRings.page-usage", category: "agentRings", order: 30, component: AgentUsagePageSettings });
sections.add({ id: "agentRings.cost", category: "agentRings", order: 35, component: AgentCostSettings });
sections.add({ id: "agentRings.workbuddy-balance", category: "agentRings", order: 32, component: WorkbuddyBalanceSettings });

export function AgentSettingsPage({ tab, ...props }: AgentSectionProps & { tab: AgentTab }) {
  return <SlotView slot={sections} group={tab} props={props} />;
}
