import { useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsThumbStrip } from "../../../components/settings/SettingsThumbStrip";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import {
  DEFAULT_TUCKED_HOVER_DELAY_MS,
  MAX_TUCKED_HOVER_DELAY_MS,
  MIN_TUCKED_HOVER_DELAY_MS,
  TUCK_LIP_HEIGHT_RANGE,
  TUCK_LIP_WIDTH_RANGE,
  TUCK_PRESET_HEIGHT,
  tuckLipHeight,
} from "../../../lib/settings/tuckLip";
import { TuckHintRows } from "./TuckHintRows";
import { TuckWhenGroups } from "./TuckWhenGroups";
import { useThumbPointer } from "./useThumbPointer";
import { TuckMock } from "./tuck/TuckMock";
import { TuckPreview } from "./tuck/TuckPreview";
import { tuckHintPaint, tuckHintRing } from "./tuck/tuckHintPaint";
import type { IslandSettings, MinimizeAction, TuckedHoverAction, TuckStyle } from "../../../lib/settings/types";
import "./TuckSettingsSection.css";

const TUCK_STYLES = ["edge", "line", "hidden"] as const satisfies readonly TuckStyle[];
const FULL_WIDTH_STEP = TUCK_LIP_WIDTH_RANGE.max + TUCK_LIP_WIDTH_RANGE.step;

export function TuckSettingsSection({
  settings,
  onSettingsChange,
}: {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const t = useTranslation();
  const { pointed, handlers } = useThumbPointer();
  const layout = t.settings.layout;
  const expand = t.settings.expand;
  const update = (patch: Partial<IslandSettings>) => onSettingsChange({ ...settings, ...patch });
  const delay = (ms: number) => (ms === 0 ? expand.instant : layout.seconds(Number((ms / 1000).toFixed(2))));
  const tuckedHoverActions: { value: TuckedHoverAction; label: string }[] = [
    { value: "reveal", label: expand.tuckedHoverReveal },
    { value: "expand", label: expand.tuckedHoverExpand },
  ];
  const minimizeActions: { value: MinimizeAction; label: string }[] = [
    { value: "tray", label: isMacOS ? layout.minimizeToMenuBar : layout.minimizeToTray },
    { value: "tuck", label: layout.minimizeToTop },
  ];
  const styleLabels: Record<TuckStyle, string> = { edge: expand.tuckStyleEdge, line: expand.tuckStyleLine, hidden: expand.tuckStyleHidden };
  const paint = tuckHintPaint(settings.tuckHintColor, settings);
  const hint = { style: settings.tuckHintStyle, paint, ring: tuckHintRing(settings.tuckHintColor, paint), breathe: false };
  const presetHeight = TUCK_PRESET_HEIGHT[settings.tuckStyle];
  const lipWidth = settings.tuckLipWidth > 0 ? settings.tuckLipWidth : FULL_WIDTH_STEP;

  return (
    <>
      <TuckWhenGroups settings={settings} onSettingsChange={onSettingsChange} />

      <SettingsGroup title={expand.tuckLookTitle}>
        <TuckPreview settings={settings} label={expand.tuckPreviewLabel} tryLabel={expand.tuckTry} tryHint={expand.tuckTryHint} />
        <SettingsRow className="tuck-settings__strip-row" title={expand.tuckStyle} hint={expand.tuckStyleHint}>
          <div className="tuck-settings__strip" {...handlers}>
            <SettingsThumbStrip<TuckStyle>
              options={TUCK_STYLES.map((value) => ({ value, label: styleLabels[value], hint: expand.tuckStyleHints[value] }))}
              value={settings.tuckStyle}
              ariaLabel={expand.tuckStyle}
              onChange={(tuckStyle) => update({ tuckStyle, tuckLipHeight: 0 })}
              renderArt={(value) => (
                <TuckMock tuckStyle={value} hint={{ ...hint, breathe: pointed === value && settings.tuckHintBreathe }} islandColor={settings.islandBackgroundColor} scale={0.6} />
              )}
            />
          </div>
        </SettingsRow>
        {settings.tuckStyle !== "hidden" && (
          <SettingsSliderRow
            title={expand.tuckLipHeight}
            hint={expand.tuckLipHeightHint}
            value={tuckLipHeight(settings.tuckStyle, settings.tuckLipHeight)}
            min={TUCK_LIP_HEIGHT_RANGE.min}
            max={TUCK_LIP_HEIGHT_RANGE.max}
            step={1}
            format={expand.pixels}
            defaultValue={presetHeight}
            resetLabel={layout.resetToDefault}
            onChange={(value) => update({ tuckLipHeight: value === presetHeight ? 0 : value })}
          />
        )}
        <SettingsSliderRow
          title={expand.tuckLipWidth}
          hint={expand.tuckLipWidthHint}
          value={lipWidth}
          min={TUCK_LIP_WIDTH_RANGE.min}
          max={FULL_WIDTH_STEP}
          step={TUCK_LIP_WIDTH_RANGE.step}
          format={(value) => (value >= FULL_WIDTH_STEP ? expand.tuckLipWidthFull : expand.pixels(value))}
          defaultValue={FULL_WIDTH_STEP}
          resetLabel={layout.resetToDefault}
          onChange={(value) => update({ tuckLipWidth: value >= FULL_WIDTH_STEP ? 0 : value })}
        />
        {settings.tuckStyle === "hidden" && <TuckHintRows settings={settings} update={update} />}
      </SettingsGroup>

      <SettingsGroup title={expand.revealTitle}>
        <SettingsRow
          title={expand.tuckedHover}
          control={
            <SettingsChoice
              value={settings.tuckedHoverAction}
              options={tuckedHoverActions}
              ariaLabel={expand.tuckedHover}
              onChange={(tuckedHoverAction) => update({ tuckedHoverAction })}
            />
          }
        />
        <SettingsSliderRow
          title={expand.tuckedHoverDelay}
          hint={expand.tuckedHoverDelayHint}
          value={settings.tuckedHoverDelayMs}
          min={MIN_TUCKED_HOVER_DELAY_MS}
          max={MAX_TUCKED_HOVER_DELAY_MS}
          step={50}
          format={delay}
          defaultValue={DEFAULT_TUCKED_HOVER_DELAY_MS}
          resetLabel={layout.resetToDefault}
          onChange={(tuckedHoverDelayMs) => update({ tuckedHoverDelayMs })}
        />
        <SettingsToggleRow
          title={expand.revealOnMessage}
          checked={settings.revealOnMessage}
          onChange={(revealOnMessage) => update({ revealOnMessage })}
        />
        <SettingsRow
          title={layout.minimizeAction}
          hint={isMacOS ? layout.minimizeHintMac : layout.minimizeHint}
          control={
            <SettingsChoice
              value={settings.minimizeAction}
              options={minimizeActions}
              ariaLabel={layout.minimizeAction}
              onChange={(minimizeAction) => update({ minimizeAction })}
            />
          }
        />
      </SettingsGroup>
    </>
  );
}
