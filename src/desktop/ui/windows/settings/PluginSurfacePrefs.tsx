import { useId } from "react";
import { islandSurfaceV1 } from "@fuyu/plugin-services";
import { SettingsInfoHint } from "../../components/settings/SettingsInfoHint";
import { SettingsSwitch } from "../../components/settings/SettingsSwitch";
import { windowServices } from "../../features/plugin-kernel/services";
import { useTranslation } from "../../i18n";
import { resolvedPluginSurfacePref } from "../../lib/plugin-surface-prefs/prefs";
import { usePluginSurfacePrefs } from "../../lib/plugin-surface-prefs/usePluginSurfacePrefs";
import type { InstalledEntry } from "./pluginEntries";
import { useIslandNotchShown } from "./useIslandNotchShown";
import "./PluginSurfacePrefs.css";

const SURFACE_SERVICE = "island.surface/v1";
const ELEVATED_CAP = "island:surface-elevated";
const FORCE_REVEAL_CAP = "island:surface-force-reveal";
const URGENT_PAGE_CAP = "island:surface-urgent-page";
const STATUS_CAP = "island:surface-status";

export function PluginSurfacePrefs({ entry }: { entry: InstalledEntry }) {
  const text = useTranslation().settings.pluginSurface;
  const prefs = usePluginSurfacePrefs();
  const notchShown = useIslandNotchShown();
  const surfaceId = useId();
  const glowId = useId();
  const holdId = useId();
  const revealId = useId();
  const elevatedId = useId();
  const forceRevealId = useId();
  const urgentPageId = useId();
  const statusId = useId();

  const override = prefs.plugins[entry.id];
  const demotion = prefs.demotions[entry.id] ?? null;
  const declared = entry.plugin.permissions ?? [];
  const declaresElevated = declared.includes(ELEVATED_CAP);
  const declaresForceReveal = declared.includes(FORCE_REVEAL_CAP);
  const declaresUrgentPage = declared.includes(URGENT_PAGE_CAP);
  const declaresStatus = declared.includes(STATUS_CAP);
  const usesSurface =
    !entry.reach ||
    entry.reach.services.includes(SURFACE_SERVICE) ||
    override !== undefined ||
    demotion !== null ||
    declaresElevated ||
    declaresForceReveal ||
    declaresUrgentPage ||
    declaresStatus;
  if (entry.plugin.tier === "restricted" || !usesSurface) return null;

  const resolved = resolvedPluginSurfacePref(prefs, entry.id);
  const revealChecked = override?.reveal ?? false;
  const forceRevealChecked = override?.forceReveal ?? false;

  const handleRestore = () => {
    prefs.restorePluginSurface(entry.id);
    void windowServices
      .get(islandSurfaceV1)
      .restorePlugin({ plugin: entry.id })
      .catch(() => undefined);
  };

  return (
    <section className="plugin-surface-prefs" data-plugin-surface-prefs={entry.id}>
      <div className="plugin-surface-prefs__head">
        <span className="plugin-surface-prefs__heading">{text.heading}</span>
        <SettingsInfoHint content={text.hint} />
      </div>
      {demotion ? (
        <div className="plugin-surface-prefs__demoted" data-plugin-surface-demoted={entry.id}>
          <p className="plugin-surface-prefs__demoted-text">{text.demotedReason(demotion.count)}</p>
          <button
            type="button"
            className="plugin-surface-prefs__restore"
            data-action="restore-surface-lane"
            aria-label={text.restoreAria(entry.title)}
            onClick={handleRestore}
          >
            {text.restoreLabel}
          </button>
        </div>
      ) : null}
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
        {notchShown ? (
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
        ) : null}
        <div className="plugin-surface-prefs__row">
          <div className="plugin-surface-prefs__copy">
            <label className="plugin-surface-prefs__label" htmlFor={holdId}>{text.holdLabel}</label>
            <SettingsInfoHint content={text.holdHint} />
          </div>
          <SettingsSwitch
            id={holdId}
            checked={resolved.hold}
            ariaLabel={text.holdAria(entry.title)}
            onChange={(checked) => prefs.setPluginPref(entry.id, { hold: checked })}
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
        {declaresElevated ? (
          <div className="plugin-surface-prefs__row">
            <div className="plugin-surface-prefs__copy">
              <label className="plugin-surface-prefs__label" htmlFor={elevatedId}>{text.elevatedLabel}</label>
              <SettingsInfoHint content={text.elevatedHint} />
            </div>
            <SettingsSwitch
              id={elevatedId}
              checked={resolved.elevated}
              ariaLabel={text.elevatedAria(entry.title)}
              onChange={(checked) => prefs.setPluginPref(entry.id, { elevated: checked })}
            />
          </div>
        ) : null}
        {declaresForceReveal ? (
          <div className="plugin-surface-prefs__row">
            <div className="plugin-surface-prefs__copy">
              <label className="plugin-surface-prefs__label" htmlFor={forceRevealId}>{text.forceRevealLabel}</label>
              <SettingsInfoHint content={text.forceRevealHint} />
            </div>
            <SettingsSwitch
              id={forceRevealId}
              checked={forceRevealChecked}
              disabled={!prefs.allowReveal}
              ariaLabel={text.forceRevealAria(entry.title)}
              onChange={(checked) => prefs.setPluginPref(entry.id, { forceReveal: checked })}
            />
          </div>
        ) : null}
        {declaresUrgentPage ? (
          <div className="plugin-surface-prefs__row">
            <div className="plugin-surface-prefs__copy">
              <label className="plugin-surface-prefs__label" htmlFor={urgentPageId}>{text.urgentPageLabel}</label>
              <SettingsInfoHint content={text.urgentPageHint} />
            </div>
            <SettingsSwitch
              id={urgentPageId}
              checked={resolved.urgentPage}
              disabled={!resolved.surface}
              ariaLabel={text.urgentPageAria(entry.title)}
              onChange={(checked) => prefs.setPluginPref(entry.id, { urgentPage: checked })}
            />
          </div>
        ) : null}
        {declaresStatus ? (
          <div className="plugin-surface-prefs__row">
            <div className="plugin-surface-prefs__copy">
              <label className="plugin-surface-prefs__label" htmlFor={statusId}>{text.statusLabel}</label>
              <SettingsInfoHint content={text.statusHint} />
            </div>
            <SettingsSwitch
              id={statusId}
              checked={resolved.status}
              disabled={!resolved.surface}
              ariaLabel={text.statusAria(entry.title)}
              onChange={(checked) => prefs.setPluginPref(entry.id, { status: checked })}
            />
          </div>
        ) : null}
        {!prefs.allowReveal ? (
          <p className="plugin-surface-prefs__note">{text.revealDisabledNote}</p>
        ) : null}
      </div>
    </section>
  );
}
