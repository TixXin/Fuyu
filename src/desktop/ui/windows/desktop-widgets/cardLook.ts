import { clampDesktopOpacity } from "../../features/desktop-widgets/appearance.ts";
import { cardOpacity, matchStylePreset } from "../../features/desktop-widgets/stylePresets.ts";
import type {
  DesktopWidgetAppearance,
  DesktopWidgetMaterial,
  DesktopWidgetStylePreset,
} from "../../features/desktop-widgets/types.ts";
import type { DesktopWidgetChrome, DesktopWidgetSlotMeta } from "../../features/plugin-kernel/slots";
import { autoInkHex } from "../../lib/theme/themeMode.ts";
import { HEX_COLOR_PATTERN, relativeLuminance } from "../../utils/color.ts";
import { resolveEffectiveDesktopMaterial } from "./configSchemaFields.ts";

const CARD_PADDING = { x: 14, y: 12 };
const PRESET_PADDING = { x: 16, y: 14 };
const FRAMELESS_PADDING = { x: 0, y: 0 };
const PRESET_ROOMY_WIDTH = 240;
const PRESET_ROOMY_HEIGHT = 160;
const PLAIN_GLASS_MAX_OPACITY = 56;
const LIFTED_TEXT_CONTRAST = 4.5;

export type DesktopCardLook = {
  defaultMaterial: DesktopWidgetMaterial;
  material: DesktopWidgetMaterial;
  preset: DesktopWidgetStylePreset | undefined;
  chromeLocked: boolean;
  allowCustomBackdrop: boolean;
  fillOpacity: number;
  padding: { x: number; y: number };
  contentWidth: number;
  contentHeight: number;
};

function defaultMaterialFor(meta?: DesktopWidgetSlotMeta): DesktopWidgetMaterial {
  if (meta?.defaultChrome === "frameless") return "frameless";
  if (meta?.defaultChrome === "glass") return "liquid-glass";
  return "solid";
}

export function materialToChrome(material: DesktopWidgetMaterial): DesktopWidgetChrome {
  if (material === "frameless") return "frameless";
  if (material === "liquid-glass") return "glass";
  return "card";
}

function cardPadding(
  material: DesktopWidgetMaterial,
  preset: DesktopWidgetStylePreset | undefined,
  width: number,
  height: number,
) {
  if (material === "frameless") return FRAMELESS_PADDING;
  return preset && width >= PRESET_ROOMY_WIDTH && height >= PRESET_ROOMY_HEIGHT ? PRESET_PADDING : CARD_PADDING;
}

function whitened(hex: string, share: number) {
  const mixed = [1, 3, 5].map((at) => {
    const channel = Number.parseInt(hex.slice(at, at + 2), 16);
    return Math.round(channel + (255 - channel) * share).toString(16).padStart(2, "0");
  });
  return `#${mixed.join("")}`;
}

export function cardLiftCap(baseBgHex: string, inkColor: string): number {
  const ink = relativeLuminance(HEX_COLOR_PATTERN.test(inkColor) ? inkColor : autoInkHex(baseBgHex));
  if (ink <= relativeLuminance(baseBgHex)) return 100;
  let cap = 0;
  while (cap < 100 && (ink + 0.05) / (relativeLuminance(whitened(baseBgHex, (cap + 1) / 100)) + 0.05) >= LIFTED_TEXT_CONTRAST) cap += 1;
  return cap;
}

export function resolveDesktopCardLook({
  appearance,
  meta,
  globalOpacity,
  width,
  height,
}: {
  appearance?: DesktopWidgetAppearance;
  meta?: DesktopWidgetSlotMeta;
  globalOpacity: number;
  width: number;
  height: number;
}): DesktopCardLook {
  const defaultMaterial = defaultMaterialFor(meta);
  const chromeLocked = Boolean(meta?.lockChrome && meta.defaultChrome === "frameless");
  const allowCustomBackdrop = meta?.allowCustomBackdrop !== false;
  const material = resolveEffectiveDesktopMaterial({
    itemMaterial: appearance?.material,
    defaultMaterial,
    chromeLocked,
    allowCustomBackdrop,
  });
  const preset = matchStylePreset(appearance?.preset, material);
  const opacity = cardOpacity(appearance, material, globalOpacity);
  const padding = cardPadding(material, preset, width, height);
  const frameless = material === "frameless";
  return {
    defaultMaterial,
    material,
    preset,
    chromeLocked,
    allowCustomBackdrop,
    fillOpacity: clampDesktopOpacity(
      material === "liquid-glass" && !preset ? Math.min(opacity, PLAIN_GLASS_MAX_OPACITY) : opacity,
    ),
    padding,
    contentWidth: frameless ? width : Math.max(64, width - padding.x * 2),
    contentHeight: frameless ? height : Math.max(48, height - padding.y * 2),
  };
}
