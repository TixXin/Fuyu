import { useEffect, useState, type KeyboardEvent } from "react";
import { BadgeCheck, ExternalLink, Info, LoaderCircle, Play, X } from "lucide-react";
import type { MarketCatalogPlugin, MarketPluginDetails } from "@fuyu/plugin-services";
import type { PluginMarketDetailTab } from "../../i18n/sections/settings/pluginMarket";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { PluginMarketCardAction, type MarketCardHandlers } from "./PluginMarketCard";
import { PluginMarketDetailTabBody } from "./PluginMarketDetailTabs";
import { OfficialMark } from "./OfficialMark";
import { builtinDisplayName, marketPluginStage1Migration } from "./pluginBuiltinMigration";
import { iconSources } from "./pluginIconSources";
import { PluginLogo } from "./PluginLogo";
import { PluginMarketBeta } from "./PluginMarketBeta";
import { PluginMarketDialog } from "./PluginMarketDialog";
import { PluginMarketShots } from "./PluginMarketShots";
import { PluginMarketTry } from "./PluginMarketTry";
import { PublisherAvatar } from "./PublisherAvatar";
import { isHttpUrl, marketClient, openHttpUrl } from "./pluginMarketActions";
import { MAX_MARKET_SCREENSHOTS, formatBytes, formatInstallCount, localized, offeredCandidate, pluginCurationTier, pluginInstalls } from "./pluginMarketModel";

const TABS: readonly PluginMarketDetailTab[] = ["readme", "changelog", "versions"];
const LINKS = ["repository", "homepage", "bugs", "funding"] as const;

export function PluginMarketDetailModal({ plugin, curated = false, isNew = false, recentUpdateVersion = null, categoryName, nameOf, onClose, ...handlers }: Omit<MarketCardHandlers, "onOpen"> & {
  plugin: MarketCatalogPlugin;
  curated?: boolean;
  isNew?: boolean;
  recentUpdateVersion?: string | null;
  categoryName: (id: string) => string;
  nameOf: (id: string) => string;
  onClose: () => void;
}) {
  const { locale } = useLocale();
  const tHost = useTranslation().settings.pluginHost;
  const text = tHost.marketPage;
  const copy = text.detail;
  const errorText = useErrorText();
  const [details, setDetails] = useState<MarketPluginDetails | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<PluginMarketDetailTab>("readme");
  const [trying, setTrying] = useState(false);

  useEffect(() => {
    let live = true;
    void marketClient
      .details({ name: plugin.name, locale })
      .then((res) => live && setDetails(res))
      .catch((failure: unknown) => live && setError(errorText(failure)));
    return () => {
      live = false;
    };
  }, [errorText, locale, plugin.name]);

  const title = localized(details?.displayName, locale, localized(plugin.displayName, locale, plugin.name));
  const migration = marketPluginStage1Migration(plugin);
  const builtinLabel = migration ? builtinDisplayName(migration.builtinId, tHost.builtinNames, title) : null;
  const fallback = localized(details?.description, locale, localized(plugin.description, locale, ""));
  const candidate = offeredCandidate(plugin);
  const latest = details?.latestVersion ?? candidate?.version ?? plugin.installedVersion;
  const latestEntry = details?.versions.find((item) => item.version === latest);
  const size = latestEntry?.size ?? (candidate?.version === latest ? candidate.size : null);
  const published = latestEntry?.publishedAt ?? (candidate?.version === latest ? candidate.publishedAt : null);
  const publisher = plugin.official ? copy.official : details?.publisherName || details?.author || plugin.publisher.github;
  const category = plugin.categories[0] ? categoryName(plugin.categories[0]) : null;
  const sub = [publisher, details && details.likes !== null ? copy.likes(details.likes) : null].filter(Boolean).join(" · ");
  const networkLabel = candidate ? (candidate.confirmation.network.length > 0 ? text.card.network : text.card.noNetwork) : null;
  const curationTier = pluginCurationTier(plugin);
  const installs = pluginInstalls(plugin);
  const curationNote = plugin.curation?.note ? localized(plugin.curation.note, locale, "") : "";
  const reviewedBy = plugin.curation?.reviewedBy ?? null;
  const reviewedDate = plugin.curation?.reviewedAt?.slice(0, 10) ?? null;
  const showCurationCallout = !plugin.official && (curationTier === "recommended" || curationTier === "verified") && Boolean(curationNote || reviewedBy);
  const showFreshTag = Boolean(candidate?.fresh && !plugin.official && !plugin.installedVersion);
  const requires = [latestEntry?.enginesFuyu ? copy.requiresFuyu(latestEntry.enginesFuyu) : null, ...Object.keys(details?.requires ?? {}).map(nameOf)].filter(Boolean).join(" · ");
  const enhances = Object.keys(details?.enhances ?? {}).map(nameOf).filter(Boolean).join(" · ");
  const info: [string, string | null | undefined][] = [
    [copy.info.version, latest ? `v${latest}` : null],
    [copy.info.installs, installs !== null && installs > 0 ? formatInstallCount(installs, locale) : null],
    [copy.info.size, typeof size === "number" ? formatBytes(size) : null],
    [copy.info.updated, published?.slice(0, 10)],
    [copy.info.requires, requires || null],
    [copy.info.enhances, enhances || null],
    [copy.info.platforms, details?.platforms.map((item) => copy.platforms[item] ?? item).join(" · ") || null],
    [copy.info.license, details?.license],
  ];
  const links = LINKS.flatMap((key) => (isHttpUrl(details?.[key]) ? [{ key, url: details[key] as string }] : []));
  const shots = (details?.screenshots ?? plugin.screenshots ?? []).filter((shot) => isHttpUrl(shot.url)).slice(0, MAX_MARKET_SCREENSHOTS);

  const onTabKey = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    const next = TABS[(TABS.indexOf(tab) + (event.key === "ArrowRight" ? 1 : TABS.length - 1)) % TABS.length];
    setTab(next);
    const list = event.currentTarget;
    requestAnimationFrame(() => list.querySelector<HTMLButtonElement>(`[data-detail-tab='${next}']`)?.focus());
  };

  return (
    <PluginMarketDialog label={title} size="wide" onClose={onClose} data={{ "data-market-detail-modal": plugin.name }}>
      <div className="plugin-dialog__head">
        <PluginLogo sources={iconSources(plugin.icon)} title={title} size="lg" />
        <div className="plugin-dialog__heading">
          <div className="market-card__line">
            <span className="plugin-dialog__title">{title}</span>
            {plugin.official ? <OfficialMark /> : null}
            {isNew ? (
              <span className="plugin-badge plugin-badge--new" title={text.card.isNewTitle} data-new="true">{text.card.isNew}</span>
            ) : recentUpdateVersion ? (
              <span className="plugin-badge plugin-badge--update" title={text.card.recentUpdateTitle} data-recent-update={recentUpdateVersion}>{text.card.recentUpdate(recentUpdateVersion)}</span>
            ) : null}
          </div>
          <span className="plugin-dialog__sub market-publisher-line" title={plugin.name}>
            {plugin.official ? null : <PublisherAvatar login={plugin.publisher.github} size="md" />}
            <span>{sub}</span>
          </span>
        </div>
        <div className="plugin-dialog__head-actions">
          {details?.try ? (
            <button className="plugin-btn plugin-btn--ghost plugin-btn--sm" type="button" aria-pressed={trying} title={copy.try.openTitle} data-market-try-open onClick={() => setTrying((value) => !value)}>
              <Play size={12} strokeWidth={2.2} aria-hidden="true" />
              {copy.try.open}
            </button>
          ) : null}
          <span className="market-card__action">
            <PluginMarketCardAction plugin={plugin} {...handlers} />
          </span>
          <button className="plugin-icon-btn" type="button" aria-label={copy.close} title={copy.close} data-autofocus onClick={onClose}>
            <X size={15} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>
      <div className="plugin-dialog__body">
        <div className="market-detail__lead" data-market-detail-lead>
          <p className={fallback ? "market-detail__summary" : "market-detail__summary market-card__desc--empty"}>
            {fallback || text.card.noDescription}
          </p>
          <div className="market-detail__tags" data-market-detail-tags>
            <span className={plugin.official ? "market-tag market-tag--accent" : "market-tag"} data-detail-tag="source">
              {plugin.origin ? copy.teamSourceTag(plugin.origin.name) : plugin.official ? copy.official : copy.community}
            </span>
            {curationTier === "recommended" ? <span className="market-tag market-tag--accent" data-detail-tag="curation">{text.card.curationTier.recommended}</span> : null}
            {curationTier === "verified" ? <span className="market-tag" data-detail-tag="curation">{text.card.curationTier.verified}</span> : null}
            {curated && !plugin.official && curationTier === "community" ? <span className="market-tag market-tag--accent" data-detail-tag="curated">{copy.curated}</span> : null}
            {category ? <span className="market-tag" data-detail-tag="category">{category}</span> : null}
            {networkLabel ? <span className="market-tag" data-detail-tag="network">{networkLabel}</span> : null}
            {showFreshTag ? <span className="market-tag market-tag--warn" data-detail-tag="fresh" title={text.card.freshTagTitle}>{text.card.freshTag}</span> : null}
          </div>
        </div>
        {migration && builtinLabel ? (
          <div className="plugin-callout plugin-callout--info" data-detail-staged={migration.builtinId}>
            <Info size={15} strokeWidth={2} aria-hidden="true" />
            <div>{copy.stagedMigrationBody(builtinLabel, migration.kind)}</div>
          </div>
        ) : null}
        {showCurationCallout ? (
          <div className="plugin-callout plugin-callout--info" data-detail-curation={curationTier}>
            <BadgeCheck size={15} strokeWidth={2} aria-hidden="true" />
            <div>
              <b>{curationTier === "recommended" ? copy.reviewHeading.recommended : copy.reviewHeading.verified}</b>
              {curationNote ? ` · ${curationNote}` : ""}
              {reviewedBy ? ` (${copy.reviewedByLine(reviewedBy, reviewedDate)})` : ""}
            </div>
          </div>
        ) : null}
        {error ? <p className="plugin-callout plugin-callout--bad" role="alert">{error}</p> : null}
        {!details && !error ? <div className="plugin-page__summary"><LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" />{copy.loading}</div> : null}
        {trying && details?.try ? <PluginMarketTry name={plugin.name} title={title} onClose={() => setTrying(false)} /> : null}
        <PluginMarketShots shots={shots} title={title} />
        {details ? (
          <div className="market-detail">
            <div className="market-detail__main">
              <div className="plugin-tabs market-detail__tabs" role="tablist" aria-label={copy.tabsLabel} onKeyDown={onTabKey}>
                {TABS.map((item) => (
                  <button key={item} className="plugin-tabs__tab" type="button" role="tab" aria-selected={tab === item} tabIndex={tab === item ? 0 : -1} data-detail-tab={item} onClick={() => setTab(item)}>
                    {copy.tabs[item]}
                  </button>
                ))}
              </div>
              <div className="market-detail__panel" role="tabpanel">
                <PluginMarketDetailTabBody tab={tab} details={details} fallback={fallback} />
              </div>
            </div>
            <aside className="market-detail__aside">
              <dl>
                {info.filter(([, value]) => value).map(([label, value]) => (
                  <div key={label}><dt>{label}</dt><dd>{value}</dd></div>
                ))}
              </dl>
              <PluginMarketBeta plugin={plugin} />
              {links.length > 0 ? (
                <div className="market-detail__links">
                  {links.map(({ key, url }) => (
                    <button key={key} className="plugin-btn plugin-btn--ghost plugin-btn--sm" type="button" data-market-link={key} onClick={() => openHttpUrl(url)}>
                      <ExternalLink size={12} strokeWidth={2.2} aria-hidden="true" />
                      {copy.links[key]}
                    </button>
                  ))}
                </div>
              ) : null}
            </aside>
          </div>
        ) : null}
      </div>
    </PluginMarketDialog>
  );
}
