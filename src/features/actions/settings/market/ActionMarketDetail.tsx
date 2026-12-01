import { useEffect, useId, useMemo, useRef, type KeyboardEvent } from "react";
import { CircleAlert, LoaderCircle, ShieldAlert, ShieldOff } from "lucide-react";
import type { MarketActionDetails } from "@fuyu/plugin-services";
import { useErrorText, useLocale, useTranslation } from "../../../../i18n";
import { ActionGlyph } from "../ActionRow";
import { ActionSteps } from "../ActionSteps";
import { ActionSummaryPanel } from "../ActionSummaryPanel";
import { toDraft, type GroupedProblems } from "../draft.ts";
import { checkAction } from "../validator.ts";
import { localizedText, revocationReason } from "./actionMarketModel";
import { useActionMarketDetail } from "./useActionMarketDetail";
import "../ActionsPage.css";
import "../ActionImport.css";
import "./ActionMarket.css";

const NO_PROBLEMS: GroupedProblems = { steps: new Map(), other: [] };

function Body({ details }: { details: MarketActionDetails }) {
  const t = useTranslation().settings;
  const text = t.pluginHost.marketPage.actions;
  const check = useMemo(() => checkAction(details.doc, { kind: "market" }), [details.doc]);
  const draft = useMemo(() => toDraft(details.doc), [details.doc]);
  return (
    <>
      <ActionSummaryPanel check={check} other={check.ok ? [] : check.errors} stepProblems={0} />
      {details.summary.surfaces.length > 0 ? (
        <div className="action-market__surfaces" data-surfaces>
          <span className="action-market__label">{text.surfaces}</span>
          {details.summary.surfaces.map((surface) => <span key={surface} className="actions-tag">{(t.actions.surfaces as Record<string, string>)[surface] ?? surface}</span>)}
        </div>
      ) : null}
      <div className="action-market__steps" data-steps-read-only>
        <span className="action-market__label">{text.steps}</span>
        <ActionSteps doc={draft} problems={NO_PROBLEMS} readOnly update={() => undefined} />
      </div>
      {details.versions.length > 1 ? (
        <div className="action-market__versions" data-versions>
          <span className="action-market__label">{text.versions}</span>
          <ul>
            {details.versions.map((item) => (
              <li key={item.version}>
                <code>{item.version}</code>
                <span>{item.publishedAt.slice(0, 10)}</span>
                <span className={`actions-tag actions-tag--${item.risk}`}>{t.actions.risk[item.risk]}</span>
                {item.urgent ? <span className="actions-tag actions-tag--warn">{text.urgent}</span> : null}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </>
  );
}

export function ActionMarketDetail({ id, available = true, onChanged, onClose }: { id: string; available?: boolean; onChanged?: () => void; onClose: () => void }) {
  const t = useTranslation().settings;
  const text = t.pluginHost.marketPage.actions;
  const errorText = useErrorText();
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const titleId = useId();
  const closeRef = useRef<HTMLButtonElement>(null);
  const detail = useActionMarketDetail(id, onChanged);
  const details = detail.state.details;
  const working = detail.busy !== null;

  useEffect(() => closeRef.current?.focus(), []);
  const close = () => {
    if (!working) onClose();
  };
  const keys = (event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    close();
  };

  const title = details ? localizedText(details.title, lang, id) : id;
  const candidate = details?.candidate ?? null;
  const revoked = details?.revoked?.level === "disable" ? revocationReason(details, lang) : null;
  const canInstall = Boolean(details && candidate && available && !(revoked !== null && candidate.version === details.installedVersion));
  const installLabel = details?.installed === "market" && candidate ? text.update(candidate.version) : text.install;

  return (
    <div className="actions-import__backdrop" onMouseDown={(event) => event.target === event.currentTarget && close()}>
      <div className="actions-import action-market-detail" role="dialog" aria-modal="true" aria-labelledby={titleId} data-action-market-detail={id} data-phase={detail.state.phase} onKeyDown={keys}>
        <div className="actions-import__head">
          <ActionGlyph icon={details?.icon ?? null} />
          <div className="actions-import__heading">
            <span className="actions-import__kicker">{text.kicker}</span>
            <span id={titleId} className="actions-import__title">{title}</span>
            <span className="actions-import__source">
              <code className="actions-import__id">{id}</code>
              {details ? <span>{details.official ? text.official : text.by(details.publisher.github)}</span> : null}
              {details ? <span>{text.version(details.version)}</span> : null}
            </span>
          </div>
        </div>
        <div className="actions-import__body">
          {details && localizedText(details.description, lang) ? <p className="actions-import__text">{localizedText(details.description, lang)}</p> : null}
          {revoked !== null && details?.installed ? (
            <p className="actions-import__warning action-market__bad" role="note" data-warning="revoked">
              <ShieldOff size={15} strokeWidth={2} aria-hidden="true" />
              <span>{text.revokedBody(revoked)}</span>
            </p>
          ) : null}
          {details?.installed === "other" && candidate ? (
            <p className="actions-import__warning" role="note" data-warning="other">
              <ShieldAlert size={15} strokeWidth={2} aria-hidden="true" />
              <span>{text.replaceOther}</span>
            </p>
          ) : null}
          {candidate?.fresh ? <p className="actions-import__text" data-note="fresh">{text.freshBody}</p> : null}
          {details?.blocked && !candidate ? <p className="actions-import__text" data-note="blocked">{text.blocked}</p> : null}
          {available ? null : <p className="actions-import__text" data-note="actions-off">{text.actionsOff}</p>}
          {detail.installed && !working ? <p className="actions-page__notice" role="status" data-note="installed">{text.installedNote}</p> : null}
          {detail.state.phase === "loading" && !details ? (
            <p className="action-market__loading"><LoaderCircle className="plugin-spin" size={14} strokeWidth={2.2} aria-hidden="true" />{text.loading}</p>
          ) : null}
          {detail.state.phase === "failed" ? (
            <p className="actions-page__error" role="alert" data-load-failed>
              <CircleAlert size={14} strokeWidth={2.2} aria-hidden="true" />
              {text.loadFailed}: {errorText(detail.state.error)}
              <button className="actions-btn actions-btn--ghost" type="button" data-action="reload" onClick={() => void detail.reload()}>{text.retry}</button>
            </p>
          ) : null}
          {details ? <Body details={details} /> : null}
          {detail.failure ? <p className="actions-page__error" role="alert">{errorText(detail.failure)}</p> : null}
        </div>
        <div className="actions-import__buttons">
          {details?.installed ? (
            <button className="actions-btn actions-btn--ghost" type="button" data-action="uninstall" disabled={working || !available} onClick={() => void detail.uninstall()}>{text.uninstall}</button>
          ) : null}
          <button ref={closeRef} className="actions-btn actions-btn--ghost" type="button" data-action="close" disabled={working} onClick={close}>{text.close}</button>
          {canInstall && candidate ? (
            <button className="actions-btn actions-btn--primary" type="button" data-action="install" disabled={working || detail.state.phase !== "ready"} onClick={() => void detail.install(candidate.version)}>
              {detail.busy === "install" ? text.installing : installLabel}
            </button>
          ) : null}
        </div>
      </div>
    </div>
  );
}
