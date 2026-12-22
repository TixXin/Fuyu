import type { DesktopWidgetAppearance, DesktopWidgetMaterial, DesktopWidgetStylePreset } from "./types.ts";

type StylePresetLook = {
  material: DesktopWidgetMaterial;
  opacity: number;
  blur?: number;
};

export const DESKTOP_STYLE_PRESETS: readonly DesktopWidgetStylePreset[] = ["ios-solid", "ios-glass"];

export const DESKTOP_STYLE_PRESET_LOOKS: Readonly<Record<DesktopWidgetStylePreset, StylePresetLook>> = {
  "ios-solid": { material: "solid", opacity: 100 },
  "ios-glass": { material: "liquid-glass", opacity: 26, blur: 20 },
};

export function matchStylePreset(
  preset: unknown,
  material: DesktopWidgetMaterial | undefined,
): DesktopWidgetStylePreset | undefined {
  const known = DESKTOP_STYLE_PRESETS.find((id) => id === preset);
  return known && DESKTOP_STYLE_PRESET_LOOKS[known].material === material ? known : undefined;
}

export function allowedStylePresets(
  materials: readonly DesktopWidgetMaterial[],
): readonly DesktopWidgetStylePreset[] {
  return DESKTOP_STYLE_PRESETS.filter((id) => materials.includes(DESKTOP_STYLE_PRESET_LOOKS[id].material));
}

export function stylePresetPatch(preset: DesktopWidgetStylePreset): Partial<DesktopWidgetAppearance> {
  return { preset, blur: undefined, ...DESKTOP_STYLE_PRESET_LOOKS[preset] };
}

export function materialPatch(
  appearance: DesktopWidgetAppearance | undefined,
  material: DesktopWidgetMaterial,
): Partial<DesktopWidgetAppearance> {
  if (!appearance?.preset) return { material };
  const look = DESKTOP_STYLE_PRESET_LOOKS[appearance.preset];
  return {
    material,
    preset: undefined,
    ...(appearance.opacity === look.opacity ? { opacity: undefined } : {}),
    ...(appearance.blur === look.blur ? { blur: undefined } : {}),
  };
}
