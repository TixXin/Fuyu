import { Check, Sparkles } from "lucide-react";
import type { MarketCatalogPlugin } from "@fuyu/plugin-services";
import { useLocale, useTranslation } from "../../i18n";
import { OfficialMark } from "./OfficialMark";
import { builtinDisplayName, marketPluginStage1Migration } from "./pluginBuiltinMigration";
import { iconSources } from "./pluginIconSources";
import { PluginLogo } from "./PluginLogo";
import { hasUpdate, localized } from "./pluginMarketModel";

export function PluginMarketWeeklyNew({
  plugins,
  onOpen,
}: {
  plugins: readonly MarketCatalogPlugin[];
  onOpen: (plugin: MarketCatalogPlugin) => void;
}) {
  const { locale } = useLocale();
  const tHost = useTranslation().settings.pluginHost;
  const copy = tHost.marketPage.sections.weeklyNew;
  const cardText = tHost.marketPage.card;
  if (plugins.length === 0) return null;
  return (
    <section className="market-whats-new" data-market-section="weekly-new" aria-label={copy.heading}>
      <span className="market-whats-new__label">
        <Sparkles size={13} strokeWidth={2.2} aria-hidden="true" />
        <span>{copy.heading}</span>
      </span>
      <div className="market-whats-new__list">
        {plugins.map((plugin) => {
          const title = localized(plugin.displayName, locale, plugin.name);
          const updating = hasUpdate(plugin);
          const migration = marketPluginStage1Migration(plugin);
          const builtinLabel = migration ? builtinDisplayName(migration.builtinId, tHost.builtinNames, title) : null;
          return (
            <button
              key={plugin.name}
              className="market-whats-new__item"
              type="button"
              data-market-weekly-new={plugin.name}
              title={copy.openTitle(title)}
              onClick={() => onOpen(plugin)}
            >
              <PluginLogo sources={iconSources(plugin.icon)} title={title} size="sm" />
              <span className="market-whats-new__name">{title}</span>
              {plugin.official ? <OfficialMark /> : null}
              {updating ? (
                <span className="market-whats-new__state market-whats-new__state--update" data-weekly-state="update">
                  {copy.update}
                </span>
              ) : migration && builtinLabel ? (
                <span className="market-whats-new__state market-whats-new__state--staged" data-weekly-state="staged" title={cardText.stagedMigration(builtinLabel, migration.kind)}>
                  {copy.stagedByKind[migration.kind]}
                </span>
              ) : plugin.installedVersion ? (
                <span className="market-whats-new__state market-whats-new__state--installed" data-weekly-state="installed">
                  <Check size={11} strokeWidth={2.5} aria-hidden="true" />
                  {copy.installed}
                </span>
              ) : null}
            </button>
          );
        })}
      </div>
    </section>
  );
}
