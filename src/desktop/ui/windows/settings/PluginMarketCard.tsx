import type { MouseEvent } from "react";
import { ArrowUpRight, Check, LayoutGrid } from "lucide-react";
import type { MarketCatalogPlugin } from "@fuyu/plugin-services";
import { useIslandPageRefused } from "../../features/plugin-kernel/islandPageRefusals";
import { useLocale, useTranslation } from "../../i18n";
import { OfficialMark } from "./OfficialMark";
import { builtinDisplayName, marketPluginStage1Migration } from "./pluginBuiltinMigration";
import { iconSources } from "./pluginIconSources";
import { PluginLogo } from "./PluginLogo";
import { PluginMarketCover } from "./PluginMarketCover";
import { formatInstallCount, hasUpdate, isDesktopCapabilityPlugin, localized, offeredCandidate, pluginCurationTier, pluginInstalls, pluginSurfaceKind } from "./pluginMarketModel";
import { marketActionCandidate } from "./pluginRowStatus";
import { PublisherAvatar } from "./PublisherAvatar";

export interface MarketCardHandlers {
  onOpen: (plugin: MarketCatalogPlugin) => void;
  onInstall: (plugin: MarketCatalogPlugin) => void;
  onManage?: (plugin: MarketCatalogPlugin) => void;
  onGoUpdate?: () => void;
  canOpenOnIsland?: (plugin: MarketCatalogPlugin) => boolean;
  onOpenOnIsland?: (plugin: MarketCatalogPlugin) => void;
  canAddToDesktop?: (plugin: MarketCatalogPlugin) => boolean;
  isOnDesktop?: (plugin: MarketCatalogPlugin) => boolean;
  onAddToDesktop?: (plugin: MarketCatalogPlugin) => void;
}

export function PluginMarketCardAction({ plugin, compact = false, onInstall, onManage, onGoUpdate, canOpenOnIsland, onOpenOnIsland, canAddToDesktop, isOnDesktop, onAddToDesktop }: Omit<MarketCardHandlers, "onOpen"> & { plugin: MarketCatalogPlugin; compact?: boolean }) {
  const { locale } = useLocale();
  const tHost = useTranslation().settings.pluginHost;
  const text = tHost.marketPage.card;
  const page = tHost.page;
  const refused = useIslandPageRefused(plugin.name);
  const title = localized(plugin.displayName, locale, plugin.name);
  const migration = marketPluginStage1Migration(plugin);
  const builtinLabel = migration ? builtinDisplayName(migration.builtinId, tHost.builtinNames, title) : null;
  const stop = (event: MouseEvent, run: () => void) => {
    event.stopPropagation();
    run();
  };
  if (plugin.blocked && !plugin.installedVersion) {
    if (plugin.blocked.reason === "platform") return <span className="market-card__blocked">{text.platform}</span>;
    return (
      <>
        <span className="market-card__blocked">{plugin.blocked.range ? text.needsFuyu(plugin.blocked.range) : text.needsNewerFuyu}</span>
        {onGoUpdate ? <button className="plugin-btn plugin-btn--sm" type="button" data-action="market-go-update" onClick={(event) => stop(event, onGoUpdate)}>{text.goUpdate}</button> : null}
      </>
    );
  }
  const action = marketActionCandidate(plugin);
  if (hasUpdate(plugin) && action) {
    return <button className="plugin-btn plugin-btn--sm plugin-btn--primary" type="button" data-action="market-update" onClick={(event) => stop(event, () => onInstall(plugin))}>{text.update(action.candidate.version)}</button>;
  }
  if (plugin.installedVersion) {
    if (migration && builtinLabel) {
      return (
        <>
          {compact ? null : (
            <span className="market-card__staged" title={text.stagedMigration(builtinLabel, migration.kind)}>
              {text.stagedBadges[migration.kind]}
            </span>
          )}
          {onManage ? (
            <button className="plugin-btn plugin-btn--sm" type="button" data-action="market-manage" title={text.manageBuiltinTitle(builtinLabel)} onClick={(event) => stop(event, () => onManage(plugin))}>
              {text.manage}
            </button>
          ) : null}
        </>
      );
    }
    return (
      <>
        {compact ? null : <span className="market-card__installed"><Check size={13} strokeWidth={2.4} aria-hidden="true" />{text.installed}</span>}
        {onManage ? <button className="plugin-btn plugin-btn--sm" type="button" data-action="market-manage" onClick={(event) => stop(event, () => onManage(plugin))}>{text.manage}</button> : null}
        {onAddToDesktop && canAddToDesktop?.(plugin) ? (
          <button
            className="plugin-btn plugin-btn--sm market-card__island"
            type="button"
            data-action="market-add-to-desktop"
            title={text.addToDesktopTitle(title)}
            aria-label={isOnDesktop?.(plugin) ? text.addedToDesktop : text.addToDesktop}
            onClick={(event) => stop(event, () => onAddToDesktop(plugin))}
          >
            <LayoutGrid size={13} strokeWidth={2.2} aria-hidden="true" />
            <span className="market-card__island-label">{isOnDesktop?.(plugin) ? text.addedToDesktop : text.addToDesktop}</span>
          </button>
        ) : null}
        {onOpenOnIsland && canOpenOnIsland?.(plugin) ? (
          <button className="plugin-btn plugin-btn--sm market-card__island" type="button" data-action="market-open-on-island" title={refused ? page.pageRefusedTitle : text.openOnIslandTitle(title)} aria-label={refused ? page.pageRefused : text.openOnIsland} onClick={(event) => stop(event, () => onOpenOnIsland(plugin))}>
            <ArrowUpRight size={13} strokeWidth={2.2} aria-hidden="true" />
            <span className="market-card__island-label">{refused ? page.pageRefused : text.openOnIsland}</span>
          </button>
        ) : null}
      </>
    );
  }
  if (plugin.revoked) return <span className="market-card__blocked market-card__blocked--bad">{text.revoked}</span>;
  if (!action) return <span className="market-card__blocked">{text.unavailable}</span>;
  return <button className="plugin-btn plugin-btn--sm plugin-btn--primary" type="button" data-action="market-install" onClick={(event) => stop(event, () => onInstall(plugin))}>{text.install}</button>;
}

export function PluginMarketCard({ plugin, categoryName, isNew = false, recentUpdateVersion = null, ...handlers }: MarketCardHandlers & { plugin: MarketCatalogPlugin; categoryName: (id: string) => string; isNew?: boolean; recentUpdateVersion?: string | null }) {
  const { locale } = useLocale();
  const tHost = useTranslation().settings.pluginHost;
  const text = tHost.marketPage.card;
  const title = localized(plugin.displayName, locale, plugin.name);
  const migration = marketPluginStage1Migration(plugin);
  const builtinLabel = migration ? builtinDisplayName(migration.builtinId, tHost.builtinNames, title) : null;
  const description = localized(plugin.description, locale, "");
  const candidate = offeredCandidate(plugin);
  const updating = hasUpdate(plugin);
  const versionLabel = updating && plugin.installedVersion && candidate?.version
    ? text.updateLine(plugin.installedVersion, candidate.version)
    : plugin.installedVersion && !updating
      ? `v${plugin.installedVersion}`
      : candidate?.version
        ? `v${candidate.version}`
        : null;
  const publisher = plugin.official ? text.officialPublisher : plugin.publisher.github;
  const sub = [publisher, versionLabel].filter(Boolean).join(" · ");
  const category = plugin.categories[0] ? categoryName(plugin.categories[0]) : null;
  const surfaceKind = pluginSurfaceKind(plugin);
  const showDesktopTag = surfaceKind === "desktop-widget" || (surfaceKind === "island" && isDesktopCapabilityPlugin(plugin));
  const curationTier = pluginCurationTier(plugin);
  const installs = pluginInstalls(plugin);
  const showFreshTag = Boolean(candidate?.fresh && !plugin.official && !plugin.installedVersion);
  return (
    <article className="market-card" data-market-plugin={plugin.name} onClick={(event) => !(event.target as Element).closest("button") && handlers.onOpen(plugin)}>
      <PluginMarketCover plugin={plugin} title={title} />
      <div className="market-card__main">
        <div className="market-card__head">
          <PluginLogo sources={iconSources(plugin.icon)} title={title} />
          <div className="market-card__title">
            <div className="market-card__line">
              <button className="market-card__name" type="button" title={title} onClick={() => handlers.onOpen(plugin)}>{title}</button>
              {plugin.official ? <OfficialMark /> : null}
              {isNew ? (
                <span className="plugin-badge plugin-badge--new" title={text.isNewTitle} data-new="true">{text.isNew}</span>
              ) : recentUpdateVersion ? (
                <span className="plugin-badge plugin-badge--update" title={text.recentUpdateTitle} data-recent-update={recentUpdateVersion}>{text.recentUpdate(recentUpdateVersion)}</span>
              ) : null}
              {plugin.revoked && plugin.installedVersion ? <span className="plugin-badge market-badge--bad">{text.revoked}</span> : null}
            </div>
            {sub ? (
              <span className="market-card__sub market-publisher-line">
                {plugin.official ? null : <PublisherAvatar login={plugin.publisher.github} />}
                <span>{sub}</span>
              </span>
            ) : null}
          </div>
        </div>
        <p className={description ? "market-card__desc" : "market-card__desc market-card__desc--empty"}>
          {description || text.noDescription}
        </p>
        {migration && builtinLabel ? (
          <p className="market-card__migration-note" data-market-migration-note={migration.builtinId}>
            {text.stagedMigration(builtinLabel, migration.kind)}
          </p>
        ) : null}
      </div>
      <div className="market-card__foot">
        <span className="market-card__tags" data-market-tags>
          {plugin.origin ? <span className="market-tag market-tag--warn" data-market-tag="origin">{text.originTag(plugin.origin.name)}</span> : null}
          {plugin.sourceMismatch ? <span className="market-tag market-tag--warn" data-market-tag="source-mismatch">{text.sourceMismatch(plugin.sourceMismatch.pinned.id === "official" ? text.officialSource : plugin.sourceMismatch.pinned.name)}</span> : null}
          {curationTier === "recommended" ? <span className="market-tag market-tag--accent" data-market-tag="curation">{text.curationTier.recommended}</span> : null}
          {curationTier === "verified" ? <span className="market-tag" data-market-tag="curation">{text.curationTier.verified}</span> : null}
          {showDesktopTag ? <span className="market-tag market-tag--accent" data-market-tag="surface">{text.desktopWidgetTag}</span> : null}
          {surfaceKind === "hybrid" ? <span className="market-tag market-tag--accent" data-market-tag="surface">{text.hybridWidgetTag}</span> : null}
          {category ? <span className="market-tag" data-market-tag="category">{category}</span> : null}
          {candidate ? (
            <span className="market-tag market-card__facts" data-market-tag="network">
              {candidate.confirmation.network.length > 0 ? text.network : text.noNetwork}
            </span>
          ) : null}
          {installs !== null && installs > 0 ? (
            <span className="market-tag" data-market-tag="installs">{text.installs(formatInstallCount(installs, locale))}</span>
          ) : null}
          {showFreshTag ? <span className="market-tag market-tag--warn" data-market-tag="fresh" title={text.freshTagTitle}>{text.freshTag}</span> : null}
        </span>
        <span className="market-card__action">
          <PluginMarketCardAction
            plugin={plugin}
            onInstall={handlers.onInstall}
            onManage={handlers.onManage}
            onGoUpdate={handlers.onGoUpdate}
            canOpenOnIsland={handlers.canOpenOnIsland}
            onOpenOnIsland={handlers.onOpenOnIsland}
            canAddToDesktop={handlers.canAddToDesktop}
            isOnDesktop={handlers.isOnDesktop}
            onAddToDesktop={handlers.onAddToDesktop}
          />
        </span>
      </div>
    </article>
  );
}
