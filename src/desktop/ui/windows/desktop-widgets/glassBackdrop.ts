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

type Point = { x: number; y: number };

export function canvasScreenOrigin(
  work: { workX?: number; workY?: number },
  monitorKey: string | null,
  scale: number,
): Point {
  if (work.workX !== undefined && work.workY !== undefined) return { x: work.workX * scale, y: work.workY * scale };
  const [x, y] = (monitorKey?.split(":")[0] ?? "").split(",").map(Number);
  return { x: Number.isFinite(x) ? x : 0, y: Number.isFinite(y) ? y : 0 };
}

export function cardScreenRect(origin: Point, card: ScreenRect, scale: number): ScreenRect {
  return {
    x: origin.x + card.x * scale,
    y: origin.y + card.y * scale,
    width: card.width * scale,
    height: card.height * scale,
  };
}

export function wallpaperOffsetInCard(target: ScreenRect, card: ScreenRect, scale: number): ScreenRect {
  return {
    x: (target.x - card.x) / scale,
    y: (target.y - card.y) / scale,
    width: target.width / scale,
    height: target.height / scale,
  };
}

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
