import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { openOcrLanguageSettings } from "./api";
import { useOcrLanguageStatus } from "./useOcrLanguageStatus";

export function ReadTextSettingsGroup() {
  const text = useTranslation().settings.screenshot;
  const status = useOcrLanguageStatus(!isMacOS);
  if (isMacOS) return null;
  const installed = status?.installed ?? [];
  const latin = installed.find((recognizer) => recognizer.tag === status?.latin);
  const english = status?.latinMissing ? false : latin?.name ?? null;
  const isNoneInstalled = status?.installed.length === 0;
  const readable = installed.length > 0 ? text.readLanguagesStatus(installed.map((recognizer) => recognizer.name), english) : undefined;
  const description = isNoneInstalled ? text.readLanguagesNone : readable;
  const open = () => {
    openOcrLanguageSettings().catch((error: unknown) => console.error("Failed to open the Windows language settings", error));
  };
  return (
    <SettingsGroup title={text.readTitle}>
      <SettingsRow
        title={text.readLanguages}
        hint={text.readLanguagesHint}
        description={description}
        control={status?.latinMissing || isNoneInstalled ? <SettingsLinkButton onClick={open}>{text.readOpenLanguages}</SettingsLinkButton> : undefined}
      />
    </SettingsGroup>
  );
}
