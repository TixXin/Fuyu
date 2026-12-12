import { SettingsGroup } from "./SettingsGroup";
import { SettingsLinkButton } from "./SettingsLinkButton";
import { SettingsRow } from "./SettingsRow";
import { useTranslation } from "../../i18n";

export function NoticeCenterLinkGroup({ onOpen }: { onOpen: () => void }) {
  const text = useTranslation().settings.noticeCenter;
  return (
    <SettingsGroup>
      <SettingsRow searchable={false} title={text.reminders} control={<SettingsLinkButton onClick={onOpen}>{text.openReminders}</SettingsLinkButton>} />
    </SettingsGroup>
  );
}
