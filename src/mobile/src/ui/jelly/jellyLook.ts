import type { PixelBuffer } from "../../../../../packages/jellyfish-pixel/src/pixelCompose.ts";
import type { PixelJellyfishStyle } from "../../../../../packages/jellyfish-pixel/src/pixelStyles.ts";
import type { Rgb } from "../../../../../packages/jellyfish-pixel/src/pixelTones.ts";

export type JellyStyle = "vector" | PixelJellyfishStyle;
export type JellyLook = "desktop" | JellyStyle;
export type PixelPath = { d: string; fill: string; opacity: number };

export const JELLY_STYLES: readonly JellyStyle[] = ["vector", "flat", "sticker", "mono", "neon", "chunky", "fine"];
export const JELLY_LOOKS: readonly JellyLook[] = ["desktop", ...JELLY_STYLES];

export function readJellyStyle(value: unknown): JellyStyle {
  return JELLY_STYLES.find((style) => style === value) ?? "vector";
}

export function readJellyLook(value: unknown): JellyLook {
  return JELLY_LOOKS.find((look) => look === value) ?? "desktop";
}

export function shownStyle(look: JellyLook, desktop: JellyStyle): JellyStyle {
  return look === "desktop" ? desktop : look;
}

export function hexRgb(hex: string): Rgb {
  const value = Number.parseInt(hex.replace("#", ""), 16);
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255];
}

export function pixelPaths(buffer: PixelBuffer): PixelPath[] {
  const groups = new Map<string, string[]>();
  const { width, height, data } = buffer;
  for (let y = 0; y < height; y += 1) {
    let x = 0;
    while (x < width) {
      const at = (y * width + x) * 4;
      if (!data[at + 3]) {
        x += 1;
        continue;
      }
      const key = `${data[at]},${data[at + 1]},${data[at + 2]},${data[at + 3]}`;
      let run = 1;
      while (x + run < width && `${data[at + run * 4]},${data[at + run * 4 + 1]},${data[at + run * 4 + 2]},${data[at + run * 4 + 3]}` === key) run += 1;
      const parts = groups.get(key) ?? [];
      parts.push(`M${x} ${y}h${run}v1h-${run}z`);
      groups.set(key, parts);
      x += run;
    }
  }
  return [...groups].map(([key, parts]) => {
    const [red, green, blue, alpha] = key.split(",").map(Number);
    return { d: parts.join(""), fill: `rgb(${red},${green},${blue})`, opacity: alpha / 255 };
  });
}
