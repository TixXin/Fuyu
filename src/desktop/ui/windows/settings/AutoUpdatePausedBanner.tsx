import { PauseCircle } from "lucide-react";
import { useLocale, useTranslation } from "../../i18n";
import { formatMarketTime } from "./pluginMarketModel";
import { PluginBanner } from "./PluginPageBanners";
import { usePluginMarketCatalog } from "./usePluginMarketCatalog";

export function AutoUpdatePausedBanner() {
  const text = useTranslation().settings.pluginHost.page.banners;
  const { locale } = useLocale();
  const { snapshot } = usePluginMarketCatalog(true);
  const paused = snapshot?.autoUpdatePaused ?? [];
  if (paused.length === 0) return null;
  return (
    <PluginBanner name="auto-update-paused" tone="warn" icon={<PauseCircle size={16} strokeWidth={2.2} />} title={text.autoUpdatePaused}>
      {paused.map(({ id, name, reason, since }) => {
        const describe = reason === "network" || reason === "behind" ? text.autoUpdatePausedNetwork : text.autoUpdatePausedUnverified;
        return <div key={id}>{describe(formatMarketTime(since, locale), id === "official" ? null : name)}</div>;
      })}
      {text.autoUpdatePausedManual}
    </PluginBanner>
  );
}
