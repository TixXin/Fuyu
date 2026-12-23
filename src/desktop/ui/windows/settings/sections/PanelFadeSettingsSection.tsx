import type { CSSProperties } from "react";
import { SettingsAdvanced } from "../../../components/settings/SettingsAdvanced";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import {
  DEFAULT_PANEL_FADE_SETTINGS,
  MAX_PANEL_FADE_END,
  MAX_PANEL_FADE_FLOOR,
  MAX_PANEL_FADE_START,
  MIN_PANEL_FADE_FLOOR,
  MIN_PANEL_FADE_SPAN,
  MIN_PANEL_FADE_START,
  ONYX_PANEL_FADE_SETTINGS,
  PANEL_FADE_CURVES,
  PANEL_FADE_DIRECTIONS,
  PANEL_FADE_PRESETS,
  PANEL_FADE_PRESET_VALUES,
  PANEL_FADE_SCOPES,
  PANEL_FADE_TINTS,
  panelFadePresetOf,
  type PanelFadeCurve,
  type PanelFadeDirection,
  type PanelFadePresetId,
  type PanelFadeScope,
  type PanelFadeSettingValues,
  type PanelFadeTint,
} from "../../../lib/settings/panelFadeSettings";
import type { IslandSettings } from "../../../lib/settings/types";
import { buildPanelFade, resolvePanelFadeDirection } from "../../../lib/theme/panelFade";
import { islandInkRgb, surfaceThemeColors } from "../../../lib/theme/themeMode";
import { isLightIsland } from "../../../utils/color";
import "./PanelFadeSettingsSection.css";

const percent = (value: number) => `${Math.round(value)}%`;

export function PanelFadeSettingsSection({
  settings,
  shown,
  onSettingsChange,
}: {
  settings: IslandSettings;
  shown: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const t = useTranslation();
  const text = t.settings.appearance.panelFade;
  const resetLabel = t.settings.layout.resetToDefault;
  const set = (patch: Partial<PanelFadeSettingValues>) => onSettingsChange({ ...settings, ...patch });
  const preset = panelFadePresetOf(settings);
  const presetOptions = [...PANEL_FADE_PRESETS, "custom" as const].map((value) => ({
    value,
    label: text.presets[value],
  }));
  const resetDefaults = settings.uiSkin === "onyx"
    ? ONYX_PANEL_FADE_SETTINGS
    : { ...DEFAULT_PANEL_FADE_SETTINGS, panelFade: true };

  return (
    <SettingsGroup
      title={text.title}
      action={
        settings.panelFade ? (
          <SettingsLinkButton onClick={() => set(resetDefaults)}>
            {text.reset}
          </SettingsLinkButton>
        ) : undefined
      }
    >
      <SettingsToggleRow
        title={text.enable}
        hint={text.enableHint}
        checked={settings.panelFade}
        onChange={(panelFade) => set({ panelFade })}
      />
      {settings.panelFade && (
        <>
          <PanelFadePreview settings={settings} shown={shown} label={text.previewLabel} />
          <SettingsRow
            indent
            className="panel-fade-row"
            title={text.preset}
              control={
                <SettingsChoice<PanelFadePresetId | "custom">
                  value={preset}
                  options={presetOptions}
                  ariaLabel={text.preset}
                  onChange={(next) => {
                    if (next !== "custom") set(PANEL_FADE_PRESET_VALUES[next]);
                  }}
                />
              }
            />
            <SettingsAdvanced indent>
              <SettingsSliderRow
                indent
                title={text.start}
                value={settings.panelFadeStart}
                min={MIN_PANEL_FADE_START}
                max={MAX_PANEL_FADE_START}
                step={1}
                format={percent}
                defaultValue={DEFAULT_PANEL_FADE_SETTINGS.panelFadeStart}
                resetLabel={resetLabel}
                onChange={(panelFadeStart) =>
                  set({
                    panelFadeStart,
                    panelFadeEnd: Math.max(settings.panelFadeEnd, panelFadeStart + MIN_PANEL_FADE_SPAN),
                  })
                }
              />
              <SettingsSliderRow
                indent
                title={text.end}
                value={settings.panelFadeEnd}
                min={settings.panelFadeStart + MIN_PANEL_FADE_SPAN}
                max={MAX_PANEL_FADE_END}
                step={1}
                format={percent}
                defaultValue={DEFAULT_PANEL_FADE_SETTINGS.panelFadeEnd}
                resetLabel={resetLabel}
                onChange={(panelFadeEnd) =>
                  set({ panelFadeEnd: Math.max(panelFadeEnd, settings.panelFadeStart + MIN_PANEL_FADE_SPAN) })
                }
              />
              <SettingsSliderRow
                indent
                title={text.floor}
                value={settings.panelFadeFloor}
                min={MIN_PANEL_FADE_FLOOR}
                max={MAX_PANEL_FADE_FLOOR}
                step={1}
                format={percent}
                defaultValue={DEFAULT_PANEL_FADE_SETTINGS.panelFadeFloor}
                resetLabel={resetLabel}
                onChange={(panelFadeFloor) => set({ panelFadeFloor })}
              />
              <SettingsSliderRow
                indent
                title={text.floorGlass}
                value={settings.panelFadeFloorGlass}
                min={MIN_PANEL_FADE_FLOOR}
                max={MAX_PANEL_FADE_FLOOR}
                step={1}
                format={percent}
                defaultValue={DEFAULT_PANEL_FADE_SETTINGS.panelFadeFloorGlass}
                resetLabel={resetLabel}
                onChange={(panelFadeFloorGlass) => set({ panelFadeFloorGlass })}
              />
              <SettingsRow
                indent
                className="panel-fade-row"
                title={text.curve}
                control={
                  <SettingsChoice<PanelFadeCurve>
                    value={settings.panelFadeCurve}
                    options={PANEL_FADE_CURVES.map((value) => ({ value, label: text.curves[value] }))}
                    ariaLabel={text.curve}
                    onChange={(panelFadeCurve) => set({ panelFadeCurve })}
                  />
                }
              />
              <SettingsRow
                indent
                className="panel-fade-row"
                title={text.direction}
                control={
                  <SettingsChoice<PanelFadeDirection>
                    value={settings.panelFadeDirection}
                    options={PANEL_FADE_DIRECTIONS.map((value) => ({ value, label: text.directions[value] }))}
                    ariaLabel={text.direction}
                    onChange={(panelFadeDirection) => set({ panelFadeDirection })}
                  />
                }
              />
              <SettingsRow
                indent
                className="panel-fade-row panel-fade-tint-row"
                title={text.tint}
                control={
                  <>
                    <SettingsChoice<PanelFadeTint>
                      value={settings.panelFadeTint}
                      options={PANEL_FADE_TINTS.map((value) => ({ value, label: text.tints[value] }))}
                      ariaLabel={text.tint}
                      onChange={(panelFadeTint) => set({ panelFadeTint })}
                    />
                    {settings.panelFadeTint === "custom" && (
                      <span className="panel-fade-swatches">
                        <label className="panel-fade-swatch" title={text.tintDarkAria}>
                          <span className="panel-fade-swatch__dot" style={{ "--panel-fade-swatch": settings.panelFadeTintColor } as CSSProperties} />
                          <span className="panel-fade-swatch__label">{text.tintDark}</span>
                          <input
                            type="color"
                            value={settings.panelFadeTintColor}
                            aria-label={text.tintDarkAria}
                            onChange={(event) => set({ panelFadeTintColor: event.currentTarget.value })}
                          />
                        </label>
                        <label className="panel-fade-swatch" title={text.tintLightAria}>
                          <span className="panel-fade-swatch__dot" style={{ "--panel-fade-swatch": settings.panelFadeTintColorLight } as CSSProperties} />
                          <span className="panel-fade-swatch__label">{text.tintLight}</span>
                          <input
                            type="color"
                            value={settings.panelFadeTintColorLight}
                            aria-label={text.tintLightAria}
                            onChange={(event) => set({ panelFadeTintColorLight: event.currentTarget.value })}
                          />
                        </label>
                      </span>
                    )}
                  </>
                }
              />
              <SettingsRow
                indent
                className="panel-fade-row"
                title={text.scope}
                control={
                  <SettingsChoice<PanelFadeScope>
                    value={settings.panelFadeScope}
                    options={PANEL_FADE_SCOPES.map((value) => ({ value, label: text.scopes[value] }))}
                    ariaLabel={text.scope}
                    onChange={(panelFadeScope) => set({ panelFadeScope })}
                  />
                }
              />
            </SettingsAdvanced>
          </>
        )}
    </SettingsGroup>
  );
}

function PanelFadePreview({
  settings,
  shown,
  label,
}: {
  settings: IslandSettings;
  shown: IslandSettings;
  label: string;
}) {
  const panelLook = surfaceThemeColors(shown, "panel");
  const isLight = isLightIsland(panelLook.islandBackgroundColor);
  const direction = resolvePanelFadeDirection(settings.panelFadeDirection, null);
  const fade = buildPanelFade({
    settings,
    backgroundColor: panelLook.islandBackgroundColor,
    opacity: settings.opacity,
    appearanceMode: settings.appearanceMode,
    isLight,
    edge: null,
    target: "expanded",
  });
  const panelStyle = {
    "--panel-fade-sample-bg": fade || panelLook.islandBackgroundColor,
    "--panel-fade-sample-ink": islandInkRgb(panelLook),
  } as CSSProperties;
  const isGlass = settings.appearanceMode === "liquidGlass";

  return (
    <div
      className={`panel-fade-preview panel-fade-preview--${direction}`}
      role="img"
      aria-label={label}
      data-search="off"
    >
      <div
        className={`panel-fade-preview__panel${isGlass ? " panel-fade-preview__panel--glass" : ""}`}
        style={panelStyle}
        aria-hidden="true"
      >
        <span className="panel-fade-preview__bar">
          <i className="panel-fade-preview__dot" />
          <i className="panel-fade-preview__pill" />
          <i className="panel-fade-preview__pill panel-fade-preview__pill--short" />
        </span>
        <span className="panel-fade-preview__card" />
        <span className="panel-fade-preview__card panel-fade-preview__card--dim" />
      </div>
    </div>
  );
}
