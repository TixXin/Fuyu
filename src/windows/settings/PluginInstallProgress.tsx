import type { MarketInstallProgress } from "@fuyu/plugin-services";
import { useTranslation } from "../../i18n";
import { installFraction, installProgressText } from "./pluginMarketModel";
import "./PluginMarket.css";

export function PluginInstallProgress({ progress, nameOf = (id) => id }: { progress: MarketInstallProgress | null; nameOf?: (id: string) => string }) {
  const copy = useTranslation().settings.pluginHost.marketPage.confirm;
  const text = copy.progress;
  const fraction = installFraction(progress);
  const percent = fraction === null ? null : Math.round(fraction * 100);
  return (
    <div className="market-progress" data-install-progress={progress?.phase ?? "waiting"} role="status">
      <div className="market-progress__track" role="progressbar" aria-label={text.label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent ?? undefined}>
        <span className="market-progress__bar" style={{ width: `${percent ?? 0}%` }} />
      </div>
      <span className="market-progress__text">
        <span>{progress ? installProgressText(progress, text, nameOf) : copy.installing}</span>
        {percent !== null && progress?.phase === "download" ? <b>{`${percent}%`}</b> : null}
      </span>
    </div>
  );
}
