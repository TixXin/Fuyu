import { useState, type CSSProperties } from "react";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsChoiceCards } from "../../../components/settings/SettingsChoiceCards";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { useTranslation } from "../../../i18n";
import { BUILTIN_THEME_IDS, BUILTIN_THEMES, builtinThemeInUse, withBuiltinTheme, type BuiltinThemeId } from "../../../lib/theme/builtinThemes";
import { GLASS_LOOK_VALUES, GLASS_LOOKS, glassLookOf, type GlassLookId } from "../../../lib/theme/glassLooks";
import { hexToRgba } from "../../../lib/settings/settings";
import { islandInkRgb, type ThemeColors } from "../../../lib/theme/themeMode";
import type { IslandCornerShape, IslandSettings } from "../../../lib/settings/types";
import "./BuiltinThemesSection.css";

export function BuiltinThemesSection({ settings, shown, onApply }: {
  settings: IslandSettings;
  shown: IslandSettings;
  onApply: (settings: IslandSettings) => void;
}) {
  const t = useTranslation().settings;
  const text = t.colors;
  const [open, setOpen] = useState(false);
  const glassInUse = settings.appearanceMode === "liquidGlass" ? glassLookOf(settings) : null;
  const inUse: ThemeCard = builtinThemeInUse(settings) ?? (glassInUse ? `glass-${glassInUse}` : "custom");
  const builtins = BUILTIN_THEME_IDS.map((id) => {
    const theme = BUILTIN_THEMES[id];
    const fillOpacity = theme.glass ? Math.min(theme.opacity, theme.glass.glassIntensity) : theme.opacity;
    return {
      value: id,
      label: text.builtinNames[id],
      hint: text.builtinHints[id],
      art: (
        <ThemeArt
          colors={theme[theme.tone]}
          opacity={fillOpacity}
          blur={theme.glass?.glassBlur}
          radius={theme.islandCornerRadius}
          cornerShape={theme.islandCornerShape}
          rim={theme.glass?.glassRim}
          onyx={theme.uiSkin === "onyx"}
          accent={theme.accentMode === "pick" ? theme.accentColor : undefined}
        />
      ),
    };
  });
  const glass = GLASS_LOOKS.map((id) => ({
    value: `glass-${id}` as const,
    label: t.appearance.glass.looks[id],
    hint: text.builtinGlassHints[id],
    art: (
      <ThemeArt
        colors={shown}
        opacity={GLASS_LOOK_VALUES[id].glassIntensity}
        blur={GLASS_LOOK_VALUES[id].glassBlur}
        radius={shown.islandCornerRadius}
        cornerShape={shown.islandCornerShape}
        rim={GLASS_LOOK_VALUES[id].glassRim}
      />
    ),
  }));
  const custom = {
    value: "custom" as const,
    label: text.builtinCustom,
    hint: text.builtinCustomHint,
    art: (
      <ThemeArt
        colors={shown}
        opacity={shown.opacity}
        blur={shown.appearanceMode === "liquidGlass" ? shown.glassBlur : undefined}
        radius={shown.islandCornerRadius}
        cornerShape={shown.islandCornerShape}
      />
    ),
  };
  const all = inUse === "custom" ? [...builtins, ...glass, custom] : [...builtins, ...glass];
  const brief = all.filter((card, index) => index < FIRST_THEMES || card.value === inUse);
  return (
    <SettingsGroup title={text.builtinTitle}>
      <SettingsRow title={text.builtin} hint={text.builtinHint} since="off">
        <SettingsChoiceCards<ThemeCard>
          value={inUse}
          ariaLabel={text.builtin}
          options={open ? all : brief}
          onChange={(id) => {
            if (id.startsWith("glass-")) onApply({ ...settings, appearanceMode: "liquidGlass", ...GLASS_LOOK_VALUES[id.slice(6) as GlassLookId] });
            else if (id !== "custom") onApply(withBuiltinTheme(settings, id as BuiltinThemeId));
          }}
        />
        <span className="builtin-themes__more">
          <SettingsLinkButton onClick={() => setOpen((was) => !was)}>
            {open ? text.builtinLess : text.builtinMore(all.length - brief.length)}
          </SettingsLinkButton>
        </span>
      </SettingsRow>
    </SettingsGroup>
  );
}

const FIRST_THEMES = 8;

type ThemeCard = BuiltinThemeId | `glass-${GlassLookId}` | "custom";

function ThemeArt({ colors, opacity, blur, radius = 24, cornerShape = "squircle", rim = false, onyx = false, accent }: {
  colors: ThemeColors;
  opacity: number;
  blur?: number;
  radius?: number;
  cornerShape?: IslandCornerShape;
  rim?: boolean;
  onyx?: boolean;
  accent?: string;
}) {
  const style = {
    "--builtin-blur": blur === undefined ? undefined : `${blur / 3}px`,
    "--builtin-fill": hexToRgba(colors.islandBackgroundColor, opacity / 100),
    "--builtin-dot": colors.pulseColor,
    "--builtin-ink": islandInkRgb(colors),
    "--builtin-radius": `${Math.min(18, Math.max(8, Math.round(radius * 0.5)))}px`,
    "--builtin-corner-shape": cornerShape,
    "--builtin-accent": accent,
  } as CSSProperties;
  const className = [
    "builtin-theme-art",
    blur !== undefined ? "builtin-theme-art--glass" : "",
    rim ? "builtin-theme-art--rim" : "",
    onyx ? "builtin-theme-art--onyx" : "",
  ].filter(Boolean).join(" ");
  return (
    <span className={className} style={style}>
      <span className="builtin-theme-art__island">
        <i />
        <b />
        <b />
      </span>
    </span>
  );
}
