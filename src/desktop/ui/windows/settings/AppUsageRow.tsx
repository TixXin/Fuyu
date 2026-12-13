import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useTranslation } from "../../i18n";
import { coreUsage, formatPercent } from "./appUsage";
import { megabytes } from "./pluginDisplay";
import { useAppUsage } from "./useAppUsage";

export function AppUsageRow({ onOpenDiagnostics }: { onOpenDiagnostics: () => void }) {
  const text = useTranslation().settings.project;
  const measuring = useTranslation().settings.pluginHost.page.diagnostics.self.measuring;
  const { summary } = useAppUsage();
  const core = coreUsage(summary);
  const now = core
    ? text.usageNow(core.cpuPercent === null ? measuring : formatPercent(core.cpuPercent), megabytes(core.memoryBytes))
    : null;
  return (
    <SettingsRow
      since="0.3.16-beta.8"
      title={text.usage}
      hint={text.usageHint}
      description={now ? <span data-usage="summary">{now}</span> : undefined}
      control={<SettingsLinkButton onClick={onOpenDiagnostics}>{text.usageAction}</SettingsLinkButton>}
    />
  );
}
