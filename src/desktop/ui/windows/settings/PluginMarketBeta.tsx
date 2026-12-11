import { useEffect, useId, useState } from "react";
import type { MarketCatalogPlugin } from "@fuyu/plugin-services";
import { SettingsInfoHint } from "../../components/settings/SettingsInfoHint";
import { SettingsSwitch } from "../../components/settings/SettingsSwitch";
import { useTranslation } from "../../i18n";
import { marketClient } from "./pluginMarketActions";

export function PluginMarketBeta({ plugin }: { plugin: MarketCatalogPlugin }) {
  const copy = useTranslation().settings.pluginHost.marketPage.detail.beta;
  const id = useId();
  const beta = plugin.beta;
  const [chosen, setChosen] = useState<boolean | null>(null);
  const [failed, setFailed] = useState(false);
  const subscribed = beta?.subscribed ?? false;
  useEffect(() => setChosen(null), [subscribed]);
  if (!beta || (!beta.subscribed && !beta.available)) return null;
  const on = chosen ?? subscribed;
  const change = (enabled: boolean) => {
    setChosen(enabled);
    setFailed(false);
    void marketClient.setBeta({ name: plugin.name, enabled }).catch(() => {
      setChosen(null);
      setFailed(true);
    });
  };
  return (
    <div className="market-detail__beta" data-market-beta={plugin.name} data-on={on ? "true" : undefined}>
      <span className="market-detail__beta-title">
        <label htmlFor={id}>{copy.label}</label>
        <SettingsInfoHint content={copy.hint} />
        <SettingsSwitch id={id} checked={on} ariaLabel={copy.label} onChange={change} />
      </span>
      <span className="market-detail__beta-note">{failed ? copy.failed : beta.available ? copy.available(beta.available) : copy.subscribedNone}</span>
    </div>
  );
}
