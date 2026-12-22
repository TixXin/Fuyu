import type { Wallpapers } from "../../lib/settings/api";
import {
  contrastFrost,
  sampleBox,
  type BackdropLuminance,
  type ScreenRect,
  type WallpaperPlacement,
} from "../../lib/theme/wallpaperSlice.ts";
import { relativeLuminance } from "../../utils/color.ts";
import { regionLuminance, type PixelSample } from "../island/wallpaperFrost.ts";

const UNREADABLE_BACKDROP: BackdropLuminance = { dark: 0, bright: 1 };
const EDGE_TOLERANCE = 1;

function imageCover(target: ScreenRect, card: ScreenRect): "all" | "part" | "none" {
  const left = target.x - card.x;
  const top = target.y - card.y;
  const right = card.x + card.width - (target.x + target.width);
  const bottom = card.y + card.height - (target.y + target.height);
  if (Math.max(left, right) >= card.width || Math.max(top, bottom) >= card.height) return "none";
  return Math.max(left, top, right, bottom) > EDGE_TOLERANCE ? "part" : "all";
}

function luminanceBehind(
  placed: WallpaperPlacement,
  fit: Wallpapers["fit"],
  sample: PixelSample | null,
  card: ScreenRect,
): BackdropLuminance | null {
  const flat = relativeLuminance(placed.color);
  const cover = !placed.image ? "none" : fit === "fit" ? imageCover(placed.target, card) : "all";
  if (cover === "none") return { dark: flat, bright: flat };
  const image = sample ? regionLuminance(sample, sampleBox(placed.target, card)) : null;
  if (!image || cover === "all") return image;
  return { dark: Math.min(image.dark, flat), bright: Math.max(image.bright, flat) };
}

export function glassGuard({
  placed,
  fit,
  sample,
  card,
  baseBgHex,
}: {
  placed: WallpaperPlacement | null;
  fit: Wallpapers["fit"];
  sample: PixelSample | null;
  card: ScreenRect;
  baseBgHex: string;
}): number {
  const behind = placed ? luminanceBehind(placed, fit, sample, card) : null;
  return contrastFrost(behind ?? UNREADABLE_BACKDROP, baseBgHex);
}
