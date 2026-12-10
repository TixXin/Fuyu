import { useId } from "react";
import { SettingsInfoHint } from "../../components/settings/SettingsInfoHint";
import { SettingsSwitch } from "../../components/settings/SettingsSwitch";
import { useTranslation } from "../../i18n";
import { noticeSwitchShown } from "../../lib/plugin-notice-mutes/mutes";
import { usePluginNoticeMutes } from "../../lib/plugin-notice-mutes/usePluginNoticeMutes";
import type { InstalledEntry } from "./pluginEntries";

export function PluginNoticeSwitch({ entry }: { entry: InstalledEntry }) {
  const text = useTranslation().settings.pluginHost.page.notices;
  const { mutes, senders, setMuted } = usePluginNoticeMutes();
  const id = useId();
  if (!noticeSwitchShown(entry.id, entry.places.includes("alerts"), mutes, senders)) return null;
  const muted = mutes.includes(entry.id);
  return (
    <div className="plugin-notice-switch" data-notice-switch={entry.id} data-muted={muted ? "true" : undefined}>
      <div className="plugin-notice-switch__copy">
        <span className="plugin-notice-switch__title">
          <label className="plugin-notice-switch__label" htmlFor={id}>{text.label}</label>
          <SettingsInfoHint content={text.hint} />
        </span>
        {muted ? <span className="plugin-notice-switch__status">{text.muted}</span> : null}
      </div>
      <SettingsSwitch id={id} checked={!muted} ariaLabel={text.aria(entry.title)} onChange={(checked) => setMuted(entry.id, !checked)} />
    </div>
  );
}
