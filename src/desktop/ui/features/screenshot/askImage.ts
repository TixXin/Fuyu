import type { Annotation } from "./annotations.ts";
import { fitWithin } from "./ask.ts";
import { composeArea } from "./drawAnnotations.ts";
import type { PixelRect } from "./selection.ts";

const QUALITY = 0.85;

export function screenshotImage(picture: HTMLCanvasElement, selection: PixelRect, items: readonly Annotation[]): string | null {
  const image = composeArea(picture, selection, selection, items);
  if (!image) return null;
  const full = document.createElement("canvas");
  full.width = image.width;
  full.height = image.height;
  full.getContext("2d")?.putImageData(image, 0, 0);
  const size = fitWithin(image.width, image.height);
  const out = document.createElement("canvas");
  out.width = size.width;
  out.height = size.height;
  const context = out.getContext("2d");
  if (!context) return null;
  context.fillStyle = "#ffffff";
  context.fillRect(0, 0, size.width, size.height);
  context.imageSmoothingQuality = "high";
  context.drawImage(full, 0, 0, size.width, size.height);
  const url = out.toDataURL("image/jpeg", QUALITY);
  full.width = 0;
  out.width = 0;
  return url.startsWith("data:image/jpeg;base64,") ? url : null;
}
