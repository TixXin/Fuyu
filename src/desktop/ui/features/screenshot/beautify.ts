import { readJson, writeJson } from "../../lib/storage.ts";

export const BEAUTIFY_KEY = "fuyu-screenshot-beautify";

export const BEAUTIFY_BACKGROUNDS = ["transparent", "white", "light", "dark", "sunset", "ocean", "grape", "forest"] as const;
export const BEAUTIFY_RATIOS = ["free", "16:9", "4:3", "1:1"] as const;
export const MAX_PADDING = 120;
export const MAX_RADIUS = 32;

export type BeautifyBackground = (typeof BEAUTIFY_BACKGROUNDS)[number];
export type BeautifyRatio = (typeof BEAUTIFY_RATIOS)[number];
export type BeautifyStyle = { enabled: boolean; background: BeautifyBackground; padding: number; radius: number; shadow: boolean; ratio: BeautifyRatio };

export const DEFAULT_BEAUTIFY: BeautifyStyle = { enabled: false, background: "ocean", padding: 48, radius: 12, shadow: true, ratio: "free" };

const BACKGROUND_CSS: Record<BeautifyBackground, string> = {
  transparent: "repeating-conic-gradient(rgb(204 204 204) 0 25%, rgb(255 255 255) 0 50%) 0 0 / 12px 12px",
  white: "rgb(255 255 255)",
  light: "rgb(242 242 247)",
  dark: "rgb(28 28 30)",
  sunset: "linear-gradient(135deg, rgb(255 154 158), rgb(250 208 196))",
  ocean: "linear-gradient(135deg, rgb(79 172 254), rgb(0 242 254))",
  grape: "linear-gradient(135deg, rgb(161 140 209), rgb(251 194 235))",
  forest: "linear-gradient(135deg, rgb(67 233 123), rgb(56 249 215))",
};

const RATIO_SIDES: Record<BeautifyRatio, [number, number] | null> = { free: null, "16:9": [16, 9], "4:3": [4, 3], "1:1": [1, 1] };

const pick = <T extends string>(choices: readonly T[], value: unknown, fallback: T): T => (choices.includes(value as T) ? (value as T) : fallback);
const within = (value: unknown, max: number, fallback: number) => (typeof value === "number" && Number.isFinite(value) ? Math.min(max, Math.max(0, Math.round(value))) : fallback);

export function normalizeBeautify(value: unknown): BeautifyStyle {
  const saved = value && typeof value === "object" ? (value as Partial<Record<keyof BeautifyStyle, unknown>>) : {};
  return {
    enabled: saved.enabled === true,
    background: pick(BEAUTIFY_BACKGROUNDS, saved.background, DEFAULT_BEAUTIFY.background),
    padding: within(saved.padding, MAX_PADDING, DEFAULT_BEAUTIFY.padding),
    radius: within(saved.radius, MAX_RADIUS, DEFAULT_BEAUTIFY.radius),
    shadow: typeof saved.shadow === "boolean" ? saved.shadow : DEFAULT_BEAUTIFY.shadow,
    ratio: pick(BEAUTIFY_RATIOS, saved.ratio, DEFAULT_BEAUTIFY.ratio),
  };
}

export function loadBeautify(): BeautifyStyle {
  return normalizeBeautify(readJson(BEAUTIFY_KEY));
}

export function saveBeautify(style: BeautifyStyle) {
  writeJson(BEAUTIFY_KEY, style);
}

export function backgroundCss(background: BeautifyBackground): string {
  return BACKGROUND_CSS[background];
}

export function beautifyRequest(style: BeautifyStyle) {
  return { background: style.background, padding: style.padding, radius: style.radius, shadow: style.shadow, ratio: style.ratio };
}

export function beautifyHeader(style: BeautifyStyle): string | null {
  return style.enabled ? encodeURIComponent(JSON.stringify(beautifyRequest(style))) : null;
}

export function beautifyLayout(content: { width: number; height: number }, style: Pick<BeautifyStyle, "padding" | "ratio">) {
  const baseWidth = content.width + style.padding * 2;
  const baseHeight = content.height + style.padding * 2;
  const sides = RATIO_SIDES[style.ratio];
  const [width, height] = !sides ? [baseWidth, baseHeight]
    : baseWidth * sides[1] >= baseHeight * sides[0] ? [baseWidth, Math.ceil((baseWidth * sides[1]) / sides[0])]
    : [Math.ceil((baseHeight * sides[0]) / sides[1]), baseHeight];
  return { width, height, left: Math.floor((width - content.width) / 2), top: Math.floor((height - content.height) / 2) };
}
