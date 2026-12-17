import { ShieldAlert } from "lucide-react";
import type { MarketRevocation } from "@fuyu/plugin-services";
import { useLocale, useTranslation } from "../../i18n";
import { reasonTexts } from "./InstalledPluginRow";
import { grantableHere, needKey, type GrantNeed } from "./pluginGrantNeeds";

export interface NeedChoice {
  chosen: ReadonlySet<string>;
  disabled: boolean;
  onToggle: (key: string) => void;
}

export function PluginGrantNeedList({ needs, choice }: { needs: readonly GrantNeed[]; choice?: NeedChoice }) {
  const t = useTranslation().settings.pluginHost;
  const copy = t.grantPrompt;
  const describe = (need: GrantNeed): { title: string; description: string } => {
    const phoneKey = need.kind === "approvals" ? "approvals" : need.kind === "system" ? need.scope : null;
    const phone = choice && phoneKey ? (copy.phone.items as Record<string, { title: string; description: string } | undefined>)[phoneKey] : undefined;
    if (phone) return phone;
    switch (need.kind) {
      case "system":
        return t.systemGrant.scopes[need.scope];
      case "pointer":
        return t.pointerGrant.scopes[need.scope];
      case "selection":
        return { title: t.selectionGrant.title, description: t.selectionGrant.description };
      case "approvals":
        return { title: copy.approvalsTitle, description: copy.approvalsDescription };
    }
  };
  return (
    <div className="plugin-panel__schema-list">
      {needs.map((need) => {
        const item = describe(need);
        const key = needKey(need);
        if (choice && grantableHere(need)) {
          return (
            <label className="plugin-panel__schema-row plugin-panel__schema-row--choice" key={key} data-grant-need={key}>
              <input type="checkbox" checked={choice.chosen.has(key)} disabled={choice.disabled} aria-label={copy.phone.choose(item.title)} onChange={() => choice.onToggle(key)} />
              <span className="plugin-panel__schema-copy">
                <span className="plugin-panel__schema-label">{item.title}</span>
                <span className="plugin-panel__schema-desc">{item.description}</span>
              </span>
            </label>
          );
        }
        return (
          <div className="plugin-panel__schema-row" key={key} data-grant-need={key}>
            <div className="plugin-panel__schema-copy">
              <span className="plugin-panel__schema-label">
                {item.title}
                {grantableHere(need) ? null : <> <span className="plugin-panel__pill">{copy.inDetails}</span></>}
              </span>
              <span className="plugin-panel__schema-desc">{item.description}</span>
            </div>
          </div>
        );
      })}
    </div>
  );
}

export function PluginGrantMarketWarning({ reasons }: { reasons: MarketRevocation["reasons"] }) {
  const copy = useTranslation().settings.pluginHost.grantPrompt;
  const { locale } = useLocale();
  return (
    <div className="plugin-callout plugin-callout--bad" data-grant-market-warning>
      <ShieldAlert size={15} strokeWidth={2.2} aria-hidden="true" />
      <div>
        <b>{copy.marketWarning}</b>
        {reasonTexts(reasons, locale).map((reason) => <div key={reason}>{reason}</div>)}
      </div>
    </div>
  );
}

export function PluginGrantWarnings({ needs }: { needs: readonly GrantNeed[] }) {
  const t = useTranslation().settings.pluginHost;
  const warnings = [
    needs.some((need) => need.kind === "system") ? t.systemGrant.riskWarning : null,
    needs.some((need) => need.kind === "pointer") ? t.pointerGrant.riskWarning : null,
    needs.some((need) => need.kind === "selection") ? t.selectionGrant.riskWarning : null,
  ].filter((text): text is string => text !== null);
  return warnings.map((text) => (
    <p key={text} className="plugin-callout plugin-callout--warn">
      <ShieldAlert size={15} strokeWidth={2.2} aria-hidden="true" />
      <span>{text}</span>
    </p>
  ));
}
