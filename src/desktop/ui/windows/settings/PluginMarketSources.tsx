import { useState } from "react";
import { Plus, RefreshCw, X } from "lucide-react";
import type { MarketSourceView } from "@fuyu/plugin-services";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { sourceErrorText } from "./marketSourceErrors";
import { marketClient } from "./pluginMarketActions";
import { PluginMarketDialog } from "./PluginMarketDialog";
import { PluginMarketSourceForm } from "./PluginMarketSourceForm";
import { useMarketSources } from "./useMarketSources";
import "./PluginPage.css";
import "./PluginMarket.css";
import "./PluginMarketSources.css";

type Step = { kind: "list" } | { kind: "add" } | { kind: "remove"; source: MarketSourceView };

export function PluginMarketSources({ onClose }: { onClose: () => void }) {
  const text = useTranslation().settings.pluginHost.marketPage.sources;
  const detail = useTranslation().settings.pluginHost.marketPage.detail;
  const errorText = useErrorText();
  const { locale } = useLocale();
  const { sources, installedFrom, reload } = useMarketSources();
  const [step, setStep] = useState<Step>({ kind: "list" });
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = (key: string, action: () => Promise<unknown>, done?: () => void) => {
    setBusy(key);
    setError(null);
    void action().then(() => {
      reload();
      done?.();
    }).catch((failure: unknown) => setError(sourceErrorText(failure, text, errorText))).finally(() => setBusy(null));
  };
  const when = (at: number | null) => (at ? text.updated(new Date(at).toLocaleString(locale)) : null);
  const nameOf = (source: MarketSourceView) => (source.official ? text.official : source.name);
  const noteFor = (source: MarketSourceView) => {
    const official = source.ignored.flatMap((item) => (item.reason === "official-name" ? [item.name] : []));
    const conflicts = source.ignored.flatMap((item) => (item.reason === "conflict" ? [text.ignoredConflict(item.name, item.with.join(", "))] : []));
    return [...(official.length > 0 ? [text.ignoredOfficial(official.join(", "))] : []), ...conflicts];
  };

  const list = (
    <>
      <div className="plugin-dialog__body" data-sources-list>
        <p className="plugin-dialog__desc">{text.intro}</p>
        <div className="market-source__list">
          {sources.map((source) => (
            <div key={source.id} className="market-source" data-source={source.id}>
              <div className="market-source__head">
                <span className="market-source__name" title={nameOf(source)}>{nameOf(source)}</span>
                <span className={source.status === "ok" ? "market-tag" : "market-tag market-tag--warn"} data-source-status={source.status}>{text.status[source.status]}</span>
                {source.official ? null : (
                  <>
                    <button className="plugin-btn plugin-btn--sm" type="button" disabled={busy !== null} data-action="source-refresh" onClick={() => run(`refresh:${source.id}`, () => marketClient.refreshSource({ id: source.id }))}>
                      <RefreshCw className={busy === `refresh:${source.id}` ? "plugin-spin" : undefined} size={12} strokeWidth={2.2} aria-hidden="true" />
                      {busy === `refresh:${source.id}` ? text.refreshing : text.refresh}
                    </button>
                    <button className="plugin-btn plugin-btn--sm plugin-btn--danger" type="button" disabled={busy !== null} data-action="source-remove" onClick={() => setStep({ kind: "remove", source })}>{text.remove}</button>
                  </>
                )}
              </div>
              <div className="market-source__meta">
                <span>{text.count(source.pluginCount)}</span>
                {when(source.updatedAt) ? <span>{when(source.updatedAt)}</span> : null}
                {source.error ? <span className="market-source__status--error">{text.reasons[source.error] ?? source.error}</span> : null}
              </div>
              {noteFor(source).map((note) => <p key={note} className="market-source__note">{note}</p>)}
            </div>
          ))}
        </div>
        {error ? <p className="plugin-callout plugin-callout--bad" role="alert">{error}</p> : null}
      </div>
      <div className="plugin-dialog__foot">
        <button className="plugin-btn" type="button" disabled={busy !== null} data-action="source-add-open" onClick={() => setStep({ kind: "add" })}>
          <Plus size={13} strokeWidth={2.2} aria-hidden="true" />
          {text.add}
        </button>
        <span className="plugin-dialog__grow" />
        <button className="plugin-btn" type="button" data-autofocus onClick={onClose}>{text.close}</button>
      </div>
    </>
  );

  const removal = (source: MarketSourceView) => (
    <>
      <div className="plugin-dialog__body" data-sources-remove={source.id}>
        <p className="plugin-dialog__desc">{text.removeBody}</p>
        {installedFrom[source.id] ? <p className="plugin-callout plugin-callout--warn">{text.removeKeep(installedFrom[source.id])}</p> : null}
        {error ? <p className="plugin-callout plugin-callout--bad" role="alert">{error}</p> : null}
      </div>
      <div className="plugin-dialog__foot">
        <span className="plugin-dialog__grow" />
        <button className="plugin-btn" type="button" disabled={busy !== null} data-autofocus onClick={() => setStep({ kind: "list" })}>{text.cancel}</button>
        <button className="plugin-btn plugin-btn--danger-solid" type="button" disabled={busy !== null} data-action="source-remove-confirm" onClick={() => run("remove", () => marketClient.removeSource({ id: source.id }), () => setStep({ kind: "list" }))}>
          {busy === "remove" ? text.removing : text.removeConfirm}
        </button>
      </div>
    </>
  );

  const title = step.kind === "add" ? text.form.title : step.kind === "remove" ? text.removeTitle(step.source.name) : text.title;
  return (
    <PluginMarketDialog label={title} size="small" busy={busy !== null} onClose={onClose} data={{ "data-sources-dialog": step.kind }}>
      <div className="plugin-dialog__head">
        <div className="plugin-dialog__heading">
          <span className="plugin-dialog__title market-dialog__title">{title}</span>
        </div>
        <div className="plugin-dialog__head-actions">
          <button className="plugin-icon-btn" type="button" disabled={busy !== null} aria-label={detail.close} title={detail.close} onClick={onClose}>
            <X size={15} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>
      {step.kind === "add" ? <PluginMarketSourceForm onBack={() => setStep({ kind: "list" })} onAdded={() => { reload(); setStep({ kind: "list" }); }} /> : step.kind === "remove" ? removal(step.source) : list}
    </PluginMarketDialog>
  );
}
