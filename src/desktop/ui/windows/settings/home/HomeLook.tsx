import type { CSSProperties } from "react";
import { Palette, Scaling } from "lucide-react";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";
import { BUILTIN_THEME_IDS, BUILTIN_THEMES, builtinThemeInUse, withBuiltinTheme } from "../../../lib/theme/builtinThemes";
import type { SettingsLink } from "../categories";
import { HomeTile } from "./HomeTile";
import { ISLAND_SIZES, ISLAND_SIZE_SCALES, islandSizeOf, type IslandSize } from "./islandSize";
import "./HomeLook.css";

const OFFERED_THEMES = 4;

export function HomeLook({ settings, onChange, onOpenPage }: {
  settings: IslandSettings;
  onChange: (patch: Partial<IslandSettings>) => void;
  onOpenPage: (page: SettingsLink) => void;
}) {
  const s = useTranslation().settings;
  const text = s.overview;
  const inUse = builtinThemeInUse(settings);
  const themes = BUILTIN_THEME_IDS.filter((id, index) => index < OFFERED_THEMES || id === inUse);
  const size = islandSizeOf(settings);
  const sizes = [...ISLAND_SIZES, ...(size === "custom" ? (["custom"] as const) : [])];
  return (
    <>
      <HomeTile icon={Palette} label={text.theme}>
        <div className="home-look__themes">
          <span className="home-look__swatches" role="group" aria-label={text.theme}>
            {themes.map((id) => {
              const { islandBackgroundColor, pulseColor } = BUILTIN_THEMES[id][BUILTIN_THEMES[id].tone];
              return (
                <button
                  key={id}
                  type="button"
                  className="home-look__swatch"
                  title={s.colors.builtinNames[id]}
                  aria-label={s.colors.builtinNames[id]}
                  aria-pressed={id === inUse}
                  style={{ "--swatch": islandBackgroundColor, "--swatch-accent": pulseColor } as CSSProperties}
                  onClick={() => onChange(withBuiltinTheme(settings, id))}
                />
              );
            })}
            {inUse === null ? (
              <button
                type="button"
                className="home-look__swatch"
                title={text.customTheme}
                aria-label={text.customTheme}
                aria-pressed="true"
                style={{ "--swatch": settings.islandBackgroundColor || BUILTIN_THEMES.default.dark.islandBackgroundColor, "--swatch-accent": settings.pulseColor } as CSSProperties}
                onClick={() => onOpenPage("theme")}
              />
            ) : null}
          </span>
          <SettingsLinkButton onClick={() => onOpenPage("theme")}>{text.moreThemes}</SettingsLinkButton>
        </div>
      </HomeTile>
      <HomeTile icon={Scaling} label={text.size} title={text.sizeHint}>
        <SettingsSelect
          value={size}
          options={sizes.map((value) => ({ value, label: text.sizes[value] }))}
          ariaLabel={text.size}
          onChange={(value) => {
            if (value !== "custom") onChange(ISLAND_SIZE_SCALES[value as IslandSize]);
          }}
        />
      </HomeTile>
    </>
  );
}
