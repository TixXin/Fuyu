import { Check, Search, ShieldOff } from "lucide-react";
import type { MarketCatalogAction } from "@fuyu/plugin-services";
import { SettingsInfoHint } from "../../../../components/settings/SettingsInfoHint";
import { useLocale, useTranslation } from "../../../../i18n";
import { ActionGlyph } from "../ActionRow";
import { actionStatus, filterActions, localizedText, sortActions, type ActionMarketSort, type ActionMarketStatus } from "./actionMarketModel";
import "./ActionMarket.css";

function StatusMark({ status, action }: { status: ActionMarketStatus; action: MarketCatalogAction }) {
  const text = useTranslation().settings.pluginHost.marketPage.actions;
  if (status === "installed") return <span className="market-card__installed"><Check size={13} strokeWidth={2.4} aria-hidden="true" />{text.installed}</span>;
  if (status === "off") return <span className="market-card__blocked">{text.off}</span>;
  if (status === "revoked") return <span className="market-card__blocked market-card__blocked--bad"><ShieldOff size={13} strokeWidth={2.2} aria-hidden="true" />{text.revoked}</span>;
  if (status === "blocked") return <span className="market-card__blocked">{text.blocked}</span>;
  if (status === "other") return <span className="market-card__blocked">{text.other}</span>;
  if (status === "update" && action.candidate) return <span className="market-card__installed">{text.update(action.candidate.version)}</span>;
  return null;
}

function ActionMarketCard({ action, onOpen }: { action: MarketCatalogAction; onOpen: (id: string) => void }) {
  const t = useTranslation().settings;
  const text = t.pluginHost.marketPage.actions;
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const title = localizedText(action.title, lang, action.id);
  const description = localizedText(action.description, lang);
  const status = actionStatus(action);
  const version = action.candidate?.version ?? action.installedVersion ?? action.latestVersion;
  const sub = [action.official ? text.official : text.by(action.publisher.github), `v${version}`].join(" · ");
  const primary = status === "install" || status === "other" || status === "update";
  return (
    <article className="market-card action-market-card" data-market-action={action.id} data-status={status} onClick={(event) => !(event.target as Element).closest("button") && onOpen(action.id)}>
      <div className="market-card__main">
        <div className="market-card__head">
          <ActionGlyph icon={action.icon} />
          <div className="market-card__title">
            <div className="market-card__line">
              <button className="market-card__name" type="button" title={title} onClick={() => onOpen(action.id)}>{title}</button>
              {action.candidate?.fresh && status !== "installed" ? <span className="plugin-badge" data-fresh="true">{text.fresh}</span> : null}
            </div>
            <span className="market-card__sub">{sub}</span>
          </div>
        </div>
        {description ? <p className="market-card__desc">{description}</p> : null}
      </div>
      <div className="market-card__foot">
        <span className="market-card__facts">
          <span className={`actions-tag actions-tag--${action.risk}`}>{t.actions.risk[action.risk]}</span>
        </span>
        <span className="market-card__action">
          <StatusMark status={status} action={action} />
          <button className={`plugin-btn plugin-btn--sm${primary ? " plugin-btn--primary" : ""}`} type="button" data-action="action-market-open" onClick={() => onOpen(action.id)}>
            {status === "install" || status === "other" ? text.install : text.open}
          </button>
        </span>
      </div>
    </article>
  );
}

export function ActionMarketSection({ actions, query, sort, available, onOpen }: {
  actions: readonly MarketCatalogAction[];
  query: string;
  sort: ActionMarketSort;
  available: boolean;
  onOpen: (id: string) => void;
}) {
  const text = useTranslation().settings.pluginHost.marketPage.actions;
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const shown = sortActions(filterActions(actions, query), sort, lang);
  return (
    <section className="market-section action-market" data-market-actions>
      <div className="plugin-page__summary action-market__summary">
        <b>{text.count(actions.length)}</b>
        <SettingsInfoHint content={text.hint} />
      </div>
      {available ? null : <p className="plugin-callout" role="note" data-actions-off>{text.actionsOff}</p>}
      {shown.length === 0 ? (
        <p className="action-market__empty" data-market-actions-empty>
          <Search size={14} strokeWidth={2} aria-hidden="true" />
          {actions.length === 0 ? text.empty : text.noMatch}
        </p>
      ) : (
        <div className="market-grid">
          {shown.map((action) => <ActionMarketCard key={action.id} action={action} onOpen={onOpen} />)}
        </div>
      )}
    </section>
  );
}
