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

export type OwnLook = { material: DesktopWidgetMaterial; opacity: number | undefined; blur: number | undefined };

export function materialPatch(
  appearance: DesktopWidgetAppearance | undefined,
  material: DesktopWidgetMaterial,
  own: OwnLook | null = null,
): Partial<DesktopWidgetAppearance> {
  const returning = own?.material === material;
  if (!appearance?.preset) return returning ? { ...own } : { material };
  const look = DESKTOP_STYLE_PRESET_LOOKS[appearance.preset];
  return {
    material,
    preset: undefined,
    ...(returning || appearance.opacity === look.opacity ? { opacity: own?.opacity } : {}),
    ...(returning || appearance.blur === look.blur ? { blur: own?.blur } : {}),
  };
}

export function rememberOwnLook(
  remembered: OwnLook | null,
  appearance: DesktopWidgetAppearance | undefined,
  material: DesktopWidgetMaterial,
): OwnLook | null {
  if (matchStylePreset(appearance?.preset, material)) return remembered;
  const own = appearance?.preset ? { ...appearance, ...materialPatch(appearance, material) } : appearance;
  return { material, opacity: own?.opacity, blur: own?.blur };
}

export function cardOpacity(
  appearance: DesktopWidgetAppearance | undefined,
  material: DesktopWidgetMaterial,
  globalOpacity: number,
): number {
  const preset = appearance?.preset;
  const leftover = preset !== undefined
    && !matchStylePreset(preset, material)
    && appearance?.opacity === DESKTOP_STYLE_PRESET_LOOKS[preset].opacity;
  return (leftover ? undefined : appearance?.opacity) ?? globalOpacity;
}
