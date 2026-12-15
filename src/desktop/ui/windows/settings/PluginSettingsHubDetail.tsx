import { ChevronLeft, ExternalLink } from "lucide-react";
import { useTranslation } from "../../i18n";
import { PluginEnableSwitch, PluginRowNotes, useVersionText, type RowAction } from "./InstalledPluginRow";
import type { InstalledEntry } from "./pluginEntries";
import { PluginSettingsTab } from "./PluginDetailTabs";
import { PluginLogo } from "./PluginLogo";

export function PluginSettingsHubDetail({ entry, stale, onBack, onAction, onOpenDetail, onRequestDisable }: {
  entry: InstalledEntry;
  stale: boolean;
  onBack: () => void;
  onAction: (action: RowAction) => void;
  onOpenDetail: () => void;
  onRequestDisable?: (entry: InstalledEntry) => boolean;
}) {
  const text = useTranslation().settings.pluginHost.page;
  const version = useVersionText(entry);
  const meta = [version?.text, entry.description].filter(Boolean).join(" · ");
  const safe = entry.enabled && entry.status.label === "safe";
  return (
    <section className="plugin-hub__detail" aria-label={entry.title} data-plugin={entry.id}>
      <button className="plugin-hub__back" type="button" onClick={onBack}>
        <ChevronLeft size={14} strokeWidth={2.2} aria-hidden="true" />
        {text.hub.back}
      </button>
      <header className="plugin-hub__head">
        <PluginLogo sources={entry.icons} title={entry.title} dim={entry.status.dot !== "ok"}>
          <span className={`plugin-icon__dot plugin-icon__dot--${entry.status.dot}`} />
        </PluginLogo>
        <div className="plugin-hub__title">
          <h3>{entry.title}</h3>
          {meta ? <p title={meta}>{meta}</p> : null}
        </div>
        <PluginEnableSwitch entry={entry} stale={stale} onRequestDisable={onRequestDisable} />
      </header>
      {entry.enabled ? null : <p className="plugin-callout" data-hub-off>{text.hub.off}</p>}
      {safe ? <p className="plugin-callout plugin-callout--warn" data-hub-safe>{text.hub.safe}</p> : null}
      {entry.setup ? <p className="plugin-callout plugin-hub__setup" data-note="setup">{text.setup.note(entry.setup.hint)}</p> : null}
      <PluginRowNotes status={entry.status} onAction={onAction} full />
      <div className={`plugin-hub__body${entry.enabled ? "" : " plugin-hub__body--off"}${safe ? " plugin-hub__body--held" : ""}`}>
        <PluginSettingsTab key={entry.id} entry={entry} />
      </div>
      <footer className="plugin-hub__foot">
        <button className="plugin-link plugin-hub__open" type="button" data-action="open-detail" onClick={onOpenDetail}>
          {text.hub.openDetail}
          <ExternalLink size={12} strokeWidth={2.2} aria-hidden="true" />
        </button>
      </footer>
    </section>
  );
}
