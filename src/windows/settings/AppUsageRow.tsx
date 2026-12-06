import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useTranslation } from "../../i18n";
import { formatPercent } from "./appUsage";
import { megabytes } from "./pluginDisplay";
import { useAppUsage } from "./useAppUsage";

export function AppUsageRow({ onOpenDiagnostics }: { onOpenDiagnostics: () => void }) {
  const text = useTranslation().settings.project;
  const measuring = useTranslation().settings.pluginHost.page.diagnostics.self.measuring;
  const { summary } = useAppUsage();
  const now = summary && summary.count > 0
    ? text.usageNow(summary.cpuPercent === null ? measuring : formatPercent(summary.cpuPercent), megabytes(summary.memoryBytes))
    : null;
  return (
    <SettingsRow
      title={text.usage}
      description={<>{text.usageHint}{now ? <><br /><span data-usage="summary">{now}</span></> : null}</>}
      control={<SettingsLinkButton onClick={onOpenDiagnostics}>{text.usageAction}</SettingsLinkButton>}
    />
  );
}
