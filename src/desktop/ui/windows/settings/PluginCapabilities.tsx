import type { ReactNode } from "react";
import { Boxes, Cpu, Eye, FileText, Globe, Hand, Repeat, TerminalSquare } from "lucide-react";
import type { PluginAbility, PluginCapabilityKind } from "../../i18n/sections/settings/pluginMarket";
import { useLocale, useTranslation } from "../../i18n";
import { capabilityItems, type CapabilityItem, type PluginCapabilities as Capabilities } from "./pluginMarketModel";
import { serviceName } from "./pluginCapabilityNames";
import "./PluginDetailModal.css";

const ICONS: Record<PluginCapabilityKind, ReactNode> = {
  replaces: <Repeat size={14} strokeWidth={2} />,
  reads: <Eye size={14} strokeWidth={2} />,
  controls: <Hand size={14} strokeWidth={2} />,
  network: <Globe size={14} strokeWidth={2} />,
  runPrograms: <TerminalSquare size={14} strokeWidth={2} />,
  files: <FileText size={14} strokeWidth={2} />,
  nodeSensitive: <Cpu size={14} strokeWidth={2} />,
  nodeApis: <Boxes size={14} strokeWidth={2} />,
};

const MODULE_KINDS = new Set<PluginCapabilityKind>(["runPrograms", "files", "nodeSensitive", "nodeApis"]);
const ABILITY_KINDS = new Set<PluginCapabilityKind>(["reads", "controls"]);

export function PluginCapabilities({ caps, note = true }: { caps: Capabilities; note?: boolean }) {
  const t = useTranslation().settings.pluginHost;
  const text = t.marketPage.capabilities;
  const { locale } = useLocale();
  const items = capabilityItems(caps);
  if (items.length === 0) return null;
  const join = (list: readonly string[]) => list.join(locale === "en" ? ", " : "、");
  const detailOf = (item: CapabilityItem) => {
    if (ABILITY_KINDS.has(item.kind)) return item.detail.map((ability) => text.abilities[ability as PluginAbility]).join(locale === "en" ? "; " : "；");
    if (item.kind === "replaces") return join(item.detail.map((service) => serviceName(service, t.builtinNames)));
    return MODULE_KINDS.has(item.kind) ? null : join(item.detail);
  };
  return (
    <section className="plugin-caps" data-plugin-capabilities>
      <h3 className="plugin-page__heading">{text.heading}</h3>
      <div className="plugin-card">
        {items.map((item) => {
          const detail = detailOf(item);
          return <div key={item.kind} className={`plugin-cap${item.sensitive ? " plugin-cap--sensitive" : ""}`} data-capability={item.kind} title={MODULE_KINDS.has(item.kind) ? text.moduleHint(join(item.detail)) : undefined}>
            <span className="plugin-cap__icon" aria-hidden="true">{ICONS[item.kind]}</span>
            <b>{text.titles[item.kind]}</b>
            {detail ? <span>{detail}</span> : null}
          </div>;
        })}
      </div>
      {note ? <p className="plugin-foot">{text.note}</p> : null}
    </section>
  );
}
