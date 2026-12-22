import { Download, LoaderCircle } from "lucide-react";
import type { MarketCatalogPlugin } from "@fuyu/plugin-services";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { PluginBanner } from "./PluginPageBanners";
import type { InstalledEntry } from "./pluginEntries";
import { noteOfKind } from "./pluginRowStatus";
import { RevocationUncheckedNote } from "./RevocationUncheckedNote";
import { useMarketUpdateAll } from "./useMarketUpdateAll";

export function PluginUpdatesBanner({ entries, live, onUpdate, onUpdated }: {
  entries: readonly InstalledEntry[];
  live: boolean;
  onUpdate?: (plugin: MarketCatalogPlugin) => void;
  onUpdated?: () => void;
}) {
  const t = useTranslation().settings.pluginHost;
  const text = t.page.banners;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const { progress, failures, run } = useMarketUpdateAll(onUpdated);
  if (entries.length === 0 && failures.length === 0 && !progress) return null;
  const join = (list: readonly string[]) => list.join(locale === "en" ? ", " : "、");
  const titleOf = (name: string) => entries.find((entry) => entry.id === name)?.title ?? name;
  const plugins = entries.flatMap((entry) => (entry.market ? [entry.market] : []));
  const [only] = plugins;
  const update = () => (plugins.length === 1 ? onUpdate?.(only) : run(plugins));
  return (
    <PluginBanner
      name="updates"
      tone="info"
      icon={<Download size={16} strokeWidth={2.2} />}
      title={text.updates(entries.length)}
      extra={(
        <>
          {live && onUpdate && plugins.length > 1 ? <RevocationUncheckedNote names={plugins.map((plugin) => plugin.name)} /> : null}
          {failures.length > 0 ? (
            <div className="plugin-banner__body" role="alert" data-update-failures>
              {failures.map((failure) => <div key={failure.name}>{`${titleOf(failure.name)}: ${errorText(failure.error)}`}</div>)}
            </div>
          ) : null}
        </>
      )}
      actions={live && onUpdate && plugins.length > 0 ? (
        <button className="plugin-btn plugin-btn--primary" type="button" data-action="update-all" disabled={progress !== null} onClick={update}>
          {progress ? <LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" /> : null}
          {progress ? t.marketPage.updateAll.running(progress.done, progress.total) : plugins.length === 1 ? t.page.actions.update : t.marketPage.updateAll.all}
        </button>
      ) : null}
    >
      {text.updatesBody(join(entries.map((entry) => `${entry.title} v${noteOfKind(entry.status, "update")?.version ?? ""}`)))}
    </PluginBanner>
  );
}
