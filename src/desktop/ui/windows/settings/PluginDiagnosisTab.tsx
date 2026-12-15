import { useEffect, useState } from "react";
import { CircleAlert, CircleCheck, Info, TriangleAlert } from "lucide-react";
import type { MarketCatalogSnapshot } from "@fuyu/plugin-services";
import { useLocale, useTranslation } from "../../i18n";
import type { SettingsPluginDiagnosisText } from "../../i18n/sections/settings/pluginDiagnosis";
import { localized, type InstalledEntry } from "./pluginEntries";
import { HOST_PROVIDER, levelOrder, marketProvidersOf, namedPlugins, problemText, type DiagnosisProblem, type DiagnosisReader, type DiagnosisUse, type PluginDiagnosis } from "./pluginDiagnosis";
import { stateOf } from "./pluginServiceStatus";
import "./PluginDiagnosisTab.css";

export interface DiagnosisLinks {
  read?: DiagnosisReader;
  plugins: readonly InstalledEntry[];
  market: MarketCatalogSnapshot | null;
  onOpenPlugin?: (id: string) => void;
  onOpenMarket?: (id: string) => void;
}

type Loaded = { diagnosis: PluginDiagnosis | null; failed: boolean };

const ICONS = { error: CircleAlert, warning: TriangleAlert, info: Info };
const CALLOUT = { error: "plugin-callout--bad", warning: "plugin-callout--warn", info: "plugin-callout--info" };

function dotOf(state: string | null): "ok" | "off" | "bad" | "wait" {
  if (state === "running") return "ok";
  if (state === "disabled" || state === null) return "off";
  return state === "failed" || state === "auto-disabled" ? "bad" : "wait";
}

function PluginLink({ id, links, text, open = false }: { id: string; links: DiagnosisLinks; text: SettingsPluginDiagnosisText; open?: boolean }) {
  const found = links.plugins.find((item) => item.id === id);
  const title = found?.title ?? id;
  if (!found || !links.onOpenPlugin) return <span className="plugin-why__name">{title}</span>;
  return <button className="plugin-link plugin-why__name" type="button" data-open-plugin={id} title={text.open(title)} onClick={() => links.onOpenPlugin?.(id)}>{open ? text.open(title) : title}</button>;
}

function ProblemItem({ problem, links, text }: { problem: DiagnosisProblem; links: DiagnosisLinks; text: SettingsPluginDiagnosisText }) {
  const { locale } = useLocale();
  const { message, fix } = problemText(text, problem);
  const Icon = ICONS[problem.level];
  const market = marketProvidersOf(links.market, problem);
  const named = namedPlugins(problem).filter((id) => links.plugins.some((item) => item.id === id));
  const titleOf = (name: string) => localized(links.market?.plugins.find((item) => item.name === name)?.displayName, locale) ?? name;
  return (
    <li className={`plugin-callout ${CALLOUT[problem.level]} plugin-why__problem`} data-problem={problem.code} data-level={problem.level}>
      <Icon size={15} strokeWidth={2.2} aria-label={text.levels[problem.level]} />
      <div className="plugin-why__body">
        <b>{message}</b>
        <span className="plugin-why__fix">{text.fixLine(fix)}</span>
        {market === null ? null : market.length === 0 ? (
          <span className="plugin-why__fix" data-market-none>{text.marketNone}</span>
        ) : (
          <span className="plugin-why__links" data-market-has>
            {text.marketHas}
            {market.map((name) => (links.onOpenMarket ? <button key={name} className="plugin-link" type="button" title={text.viewInMarket} onClick={() => links.onOpenMarket?.(name)}>{titleOf(name)}</button> : <span key={name}>{titleOf(name)}</span>))}
          </span>
        )}
        {named.length > 0 ? <span className="plugin-why__links">{named.map((id) => <PluginLink key={id} id={id} links={links} text={text} open />)}</span> : null}
      </div>
    </li>
  );
}

function UseRow({ use, links, text }: { use: DiagnosisUse; links: DiagnosisLinks; text: SettingsPluginDiagnosisText }) {
  const provider = use.plugin ?? use.provider;
  const entry = provider ? links.plugins.find((item) => item.id === provider) : undefined;
  const state = use.provider === HOST_PROVIDER ? "running" : entry ? stateOf(entry.plugin) : use.ready ? "running" : null;
  return (
    <div className="plugin-detail__row plugin-why__row" data-use={use.service ?? use.plugin}>
      <span className="plugin-detail__row-title plugin-why__mono">
        {use.service ?? use.plugin}
        {use.required === false ? <span className="plugin-badge">{text.optional}</span> : null}
      </span>
      <span className="plugin-why__sub">
        <span className={`plugin-icon__dot plugin-why__dot plugin-icon__dot--${use.ready ? "ok" : dotOf(state)}`} aria-hidden="true" />
        {use.plugin ? <>{text.requires(use.range ?? "*")} · <PluginLink id={use.plugin} links={links} text={text} /></> : use.provider === HOST_PROVIDER ? text.fromApp : use.provider ? <PluginLink id={use.provider} links={links} text={text} /> : text.nobody}
      </span>
    </div>
  );
}

export function PluginDiagnosisTab({ entry, stale, links }: { entry: InstalledEntry; stale: boolean; links: DiagnosisLinks }) {
  const text = useTranslation().settings.pluginHost.page.detail.diagnosis;
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const read = stale ? undefined : links.read;
  useEffect(() => {
    if (!read) return;
    let live = true;
    void read(entry.id)
      .then((diagnosis) => live && setLoaded({ diagnosis, failed: false }))
      .catch(() => live && setLoaded((current) => ({ diagnosis: current?.diagnosis ?? null, failed: true })));
    return () => {
      live = false;
    };
  }, [read, entry.id, entry.plugin]);
  if (!read) return <p className="plugin-callout" data-diagnosis-offline>{text.offline}</p>;
  if (!loaded) return <p className="plugin-callout" data-diagnosis-loading>{text.loading}</p>;
  const diagnosis = loaded.diagnosis;
  const problems = [...(diagnosis?.problems ?? [])].sort((a, b) => levelOrder(a.level) - levelOrder(b.level));
  return (
    <div className="plugin-why" data-diagnosis={entry.id}>
      {loaded.failed ? <p className="plugin-callout plugin-callout--warn" data-diagnosis-failed>{text.failed}</p> : null}
      <h3 className="plugin-page__heading">{text.problems}</h3>
      {problems.length === 0 ? (
        <p className="plugin-callout plugin-why__ok" data-diagnosis-ok><CircleCheck size={15} strokeWidth={2.2} aria-hidden="true" />{text.ok}</p>
      ) : (
        <ul className="plugin-why__problems">{problems.map((problem, index) => <ProblemItem key={`${problem.code}:${index}`} problem={problem} links={links} text={text} />)}</ul>
      )}
      <h3 className="plugin-page__heading">{text.uses}</h3>
      {diagnosis?.uses.length ? (
        <div className="plugin-card plugin-detail__rows" data-diagnosis-uses>{diagnosis.uses.map((use) => <UseRow key={use.service ?? use.plugin} use={use} links={links} text={text} />)}</div>
      ) : (
        <p className="plugin-callout">{text.usesNothing}</p>
      )}
      <h3 className="plugin-page__heading">{text.usedBy}</h3>
      {diagnosis?.usedBy.length ? (
        <div className="plugin-card plugin-detail__rows" data-diagnosis-used-by>
          {diagnosis.usedBy.map((user) => (
            <div key={`${user.plugin}:${user.service ?? user.range}:${user.required === false ? "soft" : "hard"}`} className="plugin-detail__row plugin-why__row">
              <span className="plugin-detail__row-title"><PluginLink id={user.plugin} links={links} text={text} /></span>
              <span className="plugin-why__sub plugin-why__mono">{user.service ? text.through(user.service) : user.required === false ? text.enhances(user.range ?? "*") : text.requires(user.range ?? "*")}</span>
            </div>
          ))}
        </div>
      ) : (
        <p className="plugin-callout">{text.usedByNobody}</p>
      )}
      {entry.plugin.source === "dev" ? <p className="plugin-foot">{text.cliHint} <code className="plugin-why__mono">{`fuyu-plugin diag ${entry.id}`}</code></p> : null}
    </div>
  );
}
