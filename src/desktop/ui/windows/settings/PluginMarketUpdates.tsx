import { Download, LoaderCircle, TriangleAlert } from "lucide-react";
import type { MarketCatalogPlugin } from "@fuyu/plugin-services";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { iconSources } from "./pluginIconSources";
import { PluginLogo } from "./PluginLogo";
import type { MarketCardHandlers } from "./PluginMarketCard";
import { bulkUpdatable, localized } from "./pluginMarketModel";
import { marketActionCandidate } from "./pluginRowStatus";
import { PluginInstallProgress } from "./PluginInstallProgress";
import { PublisherAvatar } from "./PublisherAvatar";
import { RevocationUncheckedNote } from "./RevocationUncheckedNote";
import { useInstallProgress } from "./useInstallProgress";
import { useMarketUpdateAll } from "./useMarketUpdateAll";

export function PluginMarketUpdates({ updates, handlers, onUpdated }: {
  updates: readonly MarketCatalogPlugin[];
  handlers: MarketCardHandlers;
  onUpdated?: () => void;
}) {
  const text = useTranslation().settings.pluginHost.marketPage;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const { progress, failures, run } = useMarketUpdateAll(onUpdated);
  const ready = bulkUpdatable(updates);
  const skipped = updates.length - ready.length;
  const offerAll = updates.length > 1 && ready.length > 0;
  const live = useInstallProgress(null, progress !== null);
  const titleOf = (name: string) => localized(updates.find((plugin) => plugin.name === name)?.displayName, locale, name);

  return (
    <section className="market-section" data-market-section="updates">
      <h3 className="plugin-page__heading">
        {text.sections.updates(updates.length)}
        {offerAll ? (
          <button className="plugin-btn plugin-btn--sm plugin-btn--primary" type="button" disabled={progress !== null} data-action="market-update-all" onClick={() => run(ready)}>
            {progress ? <LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" /> : <Download size={13} strokeWidth={2.2} aria-hidden="true" />}
            {progress ? text.updateAll.running(progress.done, progress.total) : skipped > 0 ? text.updateAll.some(ready.length) : text.updateAll.all}
          </button>
        ) : null}
      </h3>
      {offerAll ? <RevocationUncheckedNote names={ready.map((plugin) => plugin.name)} /> : null}
      <div className="plugin-card market-updates">
        {updates.map((plugin) => {
          const title = localized(plugin.displayName, locale, plugin.name);
          const candidate = marketActionCandidate(plugin)?.candidate;
          return (
            <div key={plugin.name} className="market-update" data-market-update={plugin.name}>
              <PluginLogo sources={iconSources(plugin.icon)} title={title} size="sm" />
              <div className="market-update__text">
                <button className="market-card__name" type="button" onClick={() => handlers.onOpen(plugin)}>{title}</button>
                {live?.name === plugin.name ? <PluginInstallProgress progress={live} nameOf={titleOf} /> : (
                  <span className="market-publisher-line">
                    {plugin.official ? null : <PublisherAvatar login={plugin.publisher.github} />}
                    <span>
                      {text.card.updateLine(plugin.installedVersion ?? "", candidate?.version ?? "")}
                      {candidate?.urgent ? <> · <span className="market-card__warn">{text.card.urgent}</span></> : null}
                      {candidate?.fresh ? ` · ${text.card.fresh}` : null}
                    </span>
                  </span>
                )}
              </div>
              <button className="plugin-btn plugin-btn--sm plugin-btn--primary" type="button" disabled={progress !== null} data-action="market-update" onClick={() => handlers.onInstall(plugin)}>{text.card.review}</button>
            </div>
          );
        })}
      </div>
      {failures.length > 0 ? (
        <div className="plugin-callout plugin-callout--bad" role="alert" data-callout="update-all-failed">
          <TriangleAlert size={15} strokeWidth={2.2} aria-hidden="true" />
          <div>
            <b>{text.updateAll.failed(failures.length)}</b>
            {failures.map((failure) => <div key={failure.name} data-update-failed={failure.name}>{`${titleOf(failure.name)}: ${errorText(failure.error)}`}</div>)}
          </div>
        </div>
      ) : null}
      {offerAll && skipped > 0 ? <p className="plugin-foot" data-update-all-skipped>{text.updateAll.skipped}</p> : null}
    </section>
  );
}
