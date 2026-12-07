import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import type { IslandSettings } from "../../../lib/settings/types";
import { AgentAskCallers } from "../asks/AgentAskCallers";
import { AgentApprovalGrants } from "./AgentApprovalGrants";
import { useAgentApprovalSettings } from "./useAgentApprovalSettings";
import { ApprovalShortcutsGroup } from "./ApprovalShortcutsGroup";

type AgentApprovalSettingsProps = {
  islandSettings?: IslandSettings;
  onIslandSettingsChange?: (settings: IslandSettings) => void;
};

export function AgentApprovalSettings({ islandSettings, onIslandSettingsChange }: AgentApprovalSettingsProps = {}) {
  const t = useTranslation();
  const text = t.settings.agent.approval;
  const expandText = t.settings.agentNotice.autoExpand;
  const [settings, setSettings] = useAgentApprovalSettings();

  const updateAutoExpand = (key: "agentAlertApproval" | "agentAlertQuestion", checked: boolean) => {
    if (!islandSettings || !onIslandSettingsChange) return;
    const nextApproval = key === "agentAlertApproval" ? checked : islandSettings.agentAlertApproval;
    const nextQuestion = key === "agentAlertQuestion" ? checked : islandSettings.agentAlertQuestion;
    onIslandSettingsChange({
      ...islandSettings,
      [key]: checked,
      agentAlertWaiting: nextApproval || nextQuestion,
    });
  };

  return (
    <>
      <SettingsGroup title={text.title} footer={<SettingsFootnote text={isMacOS ? text.hintMac : text.hint} />}>
        <SettingsToggleRow title={text.onIsland} checked={settings.onIsland} onChange={(onIsland) => setSettings({ ...settings, onIsland })} />
        {settings.onIsland && (
          <>
            <SettingsToggleRow
              indent
              title={text.whenInFront}
              description={text.whenInFrontHint}
              checked={settings.whenInFront}
              onChange={(whenInFront) => setSettings({ ...settings, whenInFront })}
            />
            {islandSettings && onIslandSettingsChange && (
              <>
                <SettingsToggleRow
                  indent
                  title={expandText.approval}
                  description={expandText.approvalHint}
                  checked={islandSettings.agentAlertApproval}
                  onChange={(checked) => updateAutoExpand("agentAlertApproval", checked)}
                />
                <SettingsToggleRow
                  indent
                  title={expandText.question}
                  description={expandText.questionHint}
                  checked={islandSettings.agentAlertQuestion}
                  onChange={(checked) => updateAutoExpand("agentAlertQuestion", checked)}
                />
              </>
            )}
          </>
        )}
      </SettingsGroup>
      <AgentAskCallers />
      <AgentApprovalGrants />
      <ApprovalShortcutsGroup active={settings.onIsland} />
    </>
  );
}
