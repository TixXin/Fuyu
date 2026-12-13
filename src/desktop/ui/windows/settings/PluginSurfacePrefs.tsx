import { useId } from "react";
import { SettingsInfoHint } from "../../components/settings/SettingsInfoHint";
import { SettingsSwitch } from "../../components/settings/SettingsSwitch";
import { useTranslation } from "../../i18n";
import { resolvedPluginSurfacePref } from "../../lib/plugin-surface-prefs/prefs";
import { usePluginSurfacePrefs } from "../../lib/plugin-surface-prefs/usePluginSurfacePrefs";
import type { InstalledEntry } from "./pluginEntries";
import "./PluginSurfacePrefs.css";

export function PluginSurfacePrefs({ entry }: { entry: InstalledEntry }) {
  const text = useTranslation().settings.pluginSurface;
  const prefs = usePluginSurfacePrefs();
  const surfaceId = useId();
  const glowId = useId();
  const revealId = useId();

  if (entry.plugin.tier === "restricted") return null;

  const resolved = resolvedPluginSurfacePref(prefs, entry.id);
  const override = prefs.plugins[entry.id];
  const revealChecked = override?.reveal ?? false;

  return (
    <section className="plugin-surface-prefs" data-plugin-surface-prefs={entry.id}>
      <div className="plugin-surface-prefs__head">
        <span className="plugin-surface-prefs__heading">{text.heading}</span>
        <SettingsInfoHint content={text.hint} />
      </div>
      <div className="plugin-surface-prefs__rows">
        <div className="plugin-surface-prefs__row">
          <div className="plugin-surface-prefs__copy">
            <label className="plugin-surface-prefs__label" htmlFor={surfaceId}>{text.surfaceLabel}</label>
            <SettingsInfoHint content={text.surfaceHint} />
          </div>
          <SettingsSwitch
            id={surfaceId}
            checked={resolved.surface}
            ariaLabel={text.surfaceAria(entry.title)}
            onChange={(checked) => prefs.setPluginPref(entry.id, { surface: checked })}
          />
        </div>
        <div className="plugin-surface-prefs__row">
          <div className="plugin-surface-prefs__copy">
            <label className="plugin-surface-prefs__label" htmlFor={glowId}>{text.glowLabel}</label>
            <SettingsInfoHint content={text.glowHint} />
          </div>
          <SettingsSwitch
            id={glowId}
            checked={resolved.glow}
            ariaLabel={text.glowAria(entry.title)}
            onChange={(checked) => prefs.setPluginPref(entry.id, { glow: checked })}
          />
        </div>
        <div className="plugin-surface-prefs__row">
          <div className="plugin-surface-prefs__copy">
            <label className="plugin-surface-prefs__label" htmlFor={revealId}>{text.revealLabel}</label>
            <SettingsInfoHint content={text.revealHint} />
          </div>
          <SettingsSwitch
            id={revealId}
            checked={revealChecked}
            disabled={!prefs.allowReveal}
            ariaLabel={text.revealAria(entry.title)}
            onChange={(checked) => prefs.setPluginPref(entry.id, { reveal: checked })}
          />
        </div>
        {!prefs.allowReveal ? (
          <p className="plugin-surface-prefs__note">{text.revealDisabledNote}</p>
        ) : null}
      </div>
    </section>
  );
}
