import { HEX_COLOR_PATTERN, isLightIsland, relativeLuminance } from "../../utils/color.ts";
import { guardColor } from "../../lib/theme/glassPalette.ts";

export const SURFACE_TINT_DEFAULT_STRENGTH = 0.24;
export const SURFACE_TINT_MAX_STRENGTH = 0.42;
export const SURFACE_TINT_MIN_PRIMARY_CONTRAST = 7.0;
export const SURFACE_TINT_MIN_MUTED_CONTRAST = 4.5;

const DARK_PRIMARY_INK = "#f8f6f0";
const LIGHT_PRIMARY_INK = "#18181e";
const MUTED_INK_ALPHA = 0.7;
const DARK_TINT_MAX_LUMINANCE = 0.12;
const LIGHT_TINT_MIN_LUMINANCE = 0.72;

type Rgb = [number, number, number];
type Hsl = [number, number, number];

export interface SafeIslandTintInput {
  color: string;
  strength?: number | null;
  baseBackground: string;
  opacity?: number;
  isLight: boolean;
  appearanceMode?: "classic" | "liquidGlass";
  primaryInk?: string;
}

export interface SafeIslandTintResult {
  backgroundHex: string;
  fill: string;
  glassTintColor: string;
  glassCover: string;
  adjusted: boolean;
  vars: Readonly<Record<string, string>>;
}

function parseHex(hex: string): Rgb {
  return [1, 3, 5].map((start) => Number.parseInt(hex.slice(start, start + 2), 16)) as Rgb;
}

function toHex([r, g, b]: Rgb): string {
  return `#${[r, g, b].map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, "0")).join("")}`;
}

function toRgba([r, g, b]: Rgb, alpha: number): string {
  const clamped = Math.round(Math.min(1, Math.max(0, alpha)) * 1000) / 1000;
  return `rgba(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}, ${clamped})`;
}

function mixRgb(base: Rgb, overlay: Rgb, ratio: number): Rgb {
  const t = Math.min(1, Math.max(0, ratio));
  return [
    base[0] + (overlay[0] - base[0]) * t,
    base[1] + (overlay[1] - base[1]) * t,
    base[2] + (overlay[2] - base[2]) * t,
  ];
}

function rgbToHsl([r, g, b]: Rgb): Hsl {
  const [red, green, blue] = [r / 255, g / 255, b / 255];
  const max = Math.max(red, green, blue);
  const min = Math.min(red, green, blue);
  const lightness = (max + min) / 2;
  if (max === min) return [0, 0, lightness];
  const delta = max - min;
  const saturation = lightness > 0.5 ? delta / (2 - max - min) : delta / (max + min);
  const hue = max === red ? (green - blue) / delta + (green < blue ? 6 : 0) : max === green ? (blue - red) / delta + 2 : (red - green) / delta + 4;
  return [hue * 60, saturation, lightness];
}

function hslToRgb([hue, saturation, lightness]: Hsl): Rgb {
  const h = (((hue % 360) + 360) % 360) / 360;
  const s = Math.min(1, Math.max(0, saturation));
  const l = Math.min(1, Math.max(0, lightness));
  if (s === 0) return [l * 255, l * 255, l * 255];
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const channel = (t: number) => {
    const x = t < 0 ? t + 1 : t > 1 ? t - 1 : t;
    if (x < 1 / 6) return p + (q - p) * 6 * x;
    if (x < 1 / 2) return q;
    if (x < 2 / 3) return p + (q - p) * (2 / 3 - x) * 6;
    return p;
  };
  return [channel(h + 1 / 3) * 255, channel(h) * 255, channel(h - 1 / 3) * 255];
}

function contrastRatioHex(first: string, second: string): number {
  const [light, dark] = [relativeLuminance(first), relativeLuminance(second)].sort((a, b) => b - a);
  return (light + 0.05) / (dark + 0.05);
}

function clampColorToTheme(color: string, isLight: boolean): { rgb: Rgb; adjusted: boolean } {
  const fits = (hex: string) => {
    const l = relativeLuminance(hex);
    return isLight ? l >= LIGHT_TINT_MIN_LUMINANCE : l <= DARK_TINT_MAX_LUMINANCE;
  };
  if (fits(color)) return { rgb: parseHex(color), adjusted: false };
  const [hue, sat0] = rgbToHsl(parseHex(color));
  const sat = Math.min(0.82, sat0);
  let low = 0;
  let high = 1;
  for (let step = 0; step < 24; step += 1) {
    const mid = (low + high) / 2;
    const candidate = toHex(hslToRgb([hue, sat, mid]));
    if (fits(candidate) === isLight) high = mid;
    else low = mid;
  }
  return { rgb: hslToRgb([hue, sat, isLight ? high : low]), adjusted: true };
}

function meetsContrast(
  backgroundHex: string,
  isLight: boolean,
  customInk?: { hex: string; minContrast: number } | null,
): boolean {
  if (isLightIsland(backgroundHex) !== isLight) return false;
  const primaryHex = isLight ? LIGHT_PRIMARY_INK : DARK_PRIMARY_INK;
  if (contrastRatioHex(primaryHex, backgroundHex) < SURFACE_TINT_MIN_PRIMARY_CONTRAST) return false;
  const mutedHex = toHex(mixRgb(parseHex(backgroundHex), parseHex(primaryHex), MUTED_INK_ALPHA));
  if (contrastRatioHex(mutedHex, backgroundHex) < SURFACE_TINT_MIN_MUTED_CONTRAST) return false;
  if (customInk && contrastRatioHex(customInk.hex, backgroundHex) < customInk.minContrast) return false;
  return true;
}

export function computeSafeIslandTint(input: SafeIslandTintInput): SafeIslandTintResult | null {
  if (typeof input.color !== "string" || !HEX_COLOR_PATTERN.test(input.color)) return null;
  const baseHex = HEX_COLOR_PATTERN.test(input.baseBackground)
    ? input.baseBackground
    : input.isLight
      ? "#f2f2f5"
      : "#000000";
  const baseRgb = parseHex(baseHex);
  const customInk =
    typeof input.primaryInk === "string" && HEX_COLOR_PATTERN.test(input.primaryInk)
      ? {
          hex: input.primaryInk,
          minContrast: Math.min(SURFACE_TINT_MIN_PRIMARY_CONTRAST, Math.max(3, contrastRatioHex(input.primaryInk, baseHex) - 0.05)),
        }
      : null;
  const rawStrength =
    typeof input.strength === "number" && Number.isFinite(input.strength)
      ? input.strength
      : SURFACE_TINT_DEFAULT_STRENGTH;
  const targetRatio = Math.min(SURFACE_TINT_MAX_STRENGTH, Math.max(0, rawStrength));
  const { rgb: safeTintRgb, adjusted: clamped } = clampColorToTheme(input.color, input.isLight);
  let ratio = targetRatio;
  let adjusted = clamped || rawStrength > SURFACE_TINT_MAX_STRENGTH;
  let candidateHex = toHex(mixRgb(baseRgb, safeTintRgb, ratio));

  if (!meetsContrast(candidateHex, input.isLight, customInk)) {
    adjusted = true;
    let low = 0;
    let high = ratio;
    for (let step = 0; step < 20; step += 1) {
      const mid = (low + high) / 2;
      const midHex = toHex(mixRgb(baseRgb, safeTintRgb, mid));
      if (meetsContrast(midHex, input.isLight, customInk)) low = mid;
      else high = mid;
    }
    ratio = low;
    candidateHex = toHex(mixRgb(baseRgb, safeTintRgb, ratio));
  }

  const opacityPct = typeof input.opacity === "number" && Number.isFinite(input.opacity) ? input.opacity : 100;
  const alpha = Math.min(1, Math.max(0.1, opacityPct / 100));
  const finalRgb = parseHex(candidateHex);
  const fill = toRgba(finalRgb, alpha);
  const glassTintColor = toRgba(finalRgb, alpha);
  const glassCover = guardColor(input.color, relativeLuminance(baseHex));

  return {
    backgroundHex: candidateHex,
    fill,
    glassTintColor,
    glassCover,
    adjusted,
    vars: {
      "--island-fill": fill,
      "--island-background-color": candidateHex,
      "--glass-tint-color": glassTintColor,
      "--glass-collapsed-tint-color": glassTintColor,
    },
  };
}
