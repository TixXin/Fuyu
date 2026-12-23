import { ArrowUpRight, LayoutGrid } from "lucide-react";
import { requestIslandPluginPage } from "../../features/plugin-kernel/api";
import { forgetIslandPageRefusal, useIslandPageRefused } from "../../features/plugin-kernel/islandPageRefusals";
import { useDesktopWidgetsBridge } from "../../features/plugin-kernel/desktopWidgetsBridge";
import { useTranslation } from "../../i18n";
import { usePluginNoticeMutes } from "../../lib/plugin-notice-mutes/usePluginNoticeMutes";
import type { InstalledEntry } from "./pluginEntries";
import { isDesktopWidgetPlugin } from "./pluginMarketModel";
import { interfaceHeld } from "./pluginRowStatus";

export function canOpenOnIsland(entry: InstalledEntry, stale: boolean): boolean {
  return entry.places.includes("page") && entry.enabled && !stale && !interfaceHeld(entry.plugin);
}

export function hasDesktopWidgetSlot(entry: InstalledEntry): boolean {
  const slots = entry.reach?.slots ?? [];
  if (slots.includes("desktop.widget/v1") || slots.includes("island.widget/v1")) return true;
  return Boolean(entry.market && isDesktopWidgetPlugin(entry.market));
}

export function openOnIsland(entry: InstalledEntry) {
  forgetIslandPageRefusal(entry.id);
  void requestIslandPluginPage(entry.id).catch((error: unknown) => console.error(`Failed to open ${entry.id} on the island`, error));
}

export function PluginPlaceTags({ entry, stale, onOpenSettings }: { entry: InstalledEntry; stale: boolean; onOpenSettings: () => void }) {
  const text = useTranslation().settings.pluginHost.page;
  const { mutes } = usePluginNoticeMutes();
  const refused = useIslandPageRefused(entry.id);
  if (entry.places.length === 0) return null;
  const canOpen = canOpenOnIsland(entry, stale);
  const muted = mutes.includes(entry.id);
  return (
    <span className="plugin-places" role="group" aria-label={text.placesLabel}>
      {entry.places.map((place) => {
        if (place === "page" && refused) {
          return <span key={place} className="plugin-place plugin-place--muted" role="status" data-place={place} data-refused="true" title={text.pageRefusedTitle}>{text.pageRefused}</span>;
        }
        if (place === "page") {
          return canOpen ? (
            <button key={place} className="plugin-place plugin-place--go" type="button" data-place={place} title={text.openPageTitle(entry.title)} onClick={() => openOnIsland(entry)}>
              {text.places.page}
              <ArrowUpRight size={11} strokeWidth={2.2} aria-hidden="true" />
            </button>
          ) : (
            <span key={place} className="plugin-place" data-place={place} title={interfaceHeld(entry.plugin) ? text.notes.interfaceHeld : text.pageOffTitle}>{text.places.page}</span>
          );
        }
        if (place === "settings") {
          return (
            <button key={place} className="plugin-place" type="button" data-place={place} title={text.openSettingsTitle} onClick={onOpenSettings}>
              {text.places.settings}
            </button>
          );
        }
        if (place === "alerts" && muted) {
          return <span key={place} className="plugin-place plugin-place--muted" data-place={place} data-muted="true" title={text.notices.mutedTitle}>{text.notices.mutedTag}</span>;
        }
        return <span key={place} className="plugin-place" data-place={place}>{text.places[place]}</span>;
      })}
    </span>
  );
}

export function PluginWhereLine({ entry, stale, onOpenSettings }: { entry: InstalledEntry; stale: boolean; onOpenSettings: () => void }) {
  const text = useTranslation().settings.pluginHost.page;
  const desktopWidgets = useDesktopWidgetsBridge();
  const canPinDesktop = desktopWidgets.available
    && entry.enabled
    && !stale
    && !interfaceHeld(entry.plugin)
    && entry.revocation?.level !== "disable"
    && hasDesktopWidgetSlot(entry);
  const pinnedOnDesktop = desktopWidgets.enabled && desktopWidgets.pluginIds.includes(entry.id);
  if (entry.places.length === 0 && !canPinDesktop) return null;
  return (
    <div className="plugin-where" data-where={entry.id}>
      {entry.places.length > 0 ? (
        <>
          <span className="plugin-where__label">{text.detail.where}</span>
          <PluginPlaceTags entry={entry} stale={stale} onOpenSettings={onOpenSettings} />
        </>
      ) : null}
      <span className="plugin-dialog__grow" />
      <span className="plugin-where__actions">
        {canPinDesktop ? (
          <button
            className="plugin-btn plugin-btn--sm"
            type="button"
            data-action="add-to-desktop"
            title={text.detail.addToDesktopTitle(entry.title)}
            onClick={() => desktopWidgets.pinPlugin(entry.id)}
          >
            <LayoutGrid size={13} strokeWidth={2.2} aria-hidden="true" />
            {pinnedOnDesktop ? text.detail.addedToDesktop : text.detail.addToDesktop}
          </button>
        ) : null}
        {canOpenOnIsland(entry, stale) ? (
          <button className="plugin-btn plugin-btn--sm" type="button" data-action="open-on-island" onClick={() => openOnIsland(entry)}>
            <ArrowUpRight size={13} strokeWidth={2.2} aria-hidden="true" />
            {text.detail.openOnIsland}
          </button>
        ) : null}
      </span>
    </div>
  );
}
