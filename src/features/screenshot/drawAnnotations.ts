import { arrowGeometry, blurRadius, magnifiedSource, mosaicBlock, normalizedRect, TEXT_LINE_HEIGHT, textOn, type Annotation } from "./annotations";
import type { PixelRect } from "./selection";
import { COVER_LINE_HEIGHT, fitText } from "./translateInPlace";

export { TEXT_LINE_HEIGHT };
export const ANNOTATION_FONT = '"Microsoft YaHei UI", "Segoe UI", -apple-system, BlinkMacSystemFont, "PingFang SC", sans-serif';
const HIGHLIGHTER_ALPHA = 0.38;
const SOFT_FILL_ALPHA = 0.28;

function fillShape(context: CanvasRenderingContext2D, fill: "soft" | "solid" | undefined, color: string, shape: () => void) {
  if (!fill) return;
  context.save();
  context.fillStyle = color;
  if (fill === "soft") context.globalAlpha = SOFT_FILL_ALPHA;
  shape();
  context.restore();
}

function drawMagnifier(context: CanvasRenderingContext2D, picture: CanvasImageSource | null, item: { color: string; width: number; from: { x: number; y: number }; to: { x: number; y: number } }) {
  const frame = normalizedRect(item.from, item.to);
  const source = magnifiedSource(frame);
  const radius = Math.min(frame.width, frame.height, item.width * 4) / 2;
  context.beginPath();
  context.roundRect(frame.x, frame.y, frame.width, frame.height, radius);
  if (picture && source.width >= 1 && source.height >= 1) {
    context.save();
    context.clip();
    context.imageSmoothingEnabled = true;
    context.imageSmoothingQuality = "high";
    context.drawImage(picture, source.x, source.y, source.width, source.height, frame.x, frame.y, frame.width, frame.height);
    context.restore();
  }
  context.strokeStyle = item.color;
  context.lineWidth = item.width;
  context.stroke();
}

function drawCover(context: CanvasRenderingContext2D, item: Extract<Annotation, { kind: "cover" }>) {
  const rect = normalizedRect(item.from, item.to);
  context.fillStyle = item.background;
  context.fillRect(rect.x, rect.y, rect.width, rect.height);
  const pad = Math.max(1, Math.round(item.size * 0.1));
  const measure = (text: string, size: number) => {
    context.font = `${size}px ${ANNOTATION_FONT}`;
    return context.measureText(text).width;
  };
  const { size, lines } = fitText(measure, item.text, rect.width - pad * 2, rect.height - pad * 2, item.size);
  context.font = `${size}px ${ANNOTATION_FONT}`;
  context.fillStyle = item.color;
  context.textBaseline = "top";
  const step = size * COVER_LINE_HEIGHT;
  const top = rect.y + Math.max(pad, (rect.height - lines.length * step) / 2) + (step - size) / 2;
  lines.forEach((line, index) => context.fillText(line, rect.x + pad, top + index * step));
}

function drawTextBox(context: CanvasRenderingContext2D, item: { color: string; size: number; at: { x: number; y: number }; text: string }) {
  const lines = item.text.split("\n");
  const pad = item.size * 0.3;
  const width = Math.max(...lines.map((line) => context.measureText(line).width));
  const height = lines.length * item.size * TEXT_LINE_HEIGHT;
  context.fillStyle = item.color;
  context.beginPath();
  context.roundRect(item.at.x - pad, item.at.y - pad, width + pad * 2, height + pad * 2, pad);
  context.fill();
  context.fillStyle = textOn(item.color);
}
export const SPOTLIGHT_DIM = "rgba(0, 0, 0, 0.55)";

function strokePath(context: CanvasRenderingContext2D, points: readonly { x: number; y: number }[]) {
  context.beginPath();
  points.forEach((point, index) => (index === 0 ? context.moveTo(point.x, point.y) : context.lineTo(point.x, point.y)));
  context.stroke();
}

const mosaicScratch = document.createElement("canvas");

function drawMosaic(context: CanvasRenderingContext2D, picture: CanvasImageSource, rect: PixelRect, block: number) {
  const x = Math.round(rect.x);
  const y = Math.round(rect.y);
  const width = Math.round(rect.width);
  const height = Math.round(rect.height);
  if (width < 1 || height < 1) return;
  mosaicScratch.width = Math.max(1, Math.ceil(width / block));
  mosaicScratch.height = Math.max(1, Math.ceil(height / block));
  const shrink = mosaicScratch.getContext("2d");
  if (!shrink) return;
  shrink.imageSmoothingEnabled = true;
  shrink.imageSmoothingQuality = "high";
  shrink.drawImage(picture, x, y, width, height, 0, 0, mosaicScratch.width, mosaicScratch.height);
  context.save();
  context.imageSmoothingEnabled = false;
  context.drawImage(mosaicScratch, 0, 0, mosaicScratch.width, mosaicScratch.height, x, y, width, height);
  context.restore();
}

const blurScratch = document.createElement("canvas");

function drawBlur(context: CanvasRenderingContext2D, picture: CanvasImageSource, rect: PixelRect, radius: number) {
  const x = Math.round(rect.x);
  const y = Math.round(rect.y);
  const width = Math.round(rect.width);
  const height = Math.round(rect.height);
  if (width < 1 || height < 1) return;
  const pad = radius * 2;
  const step = Math.max(2, radius);
  blurScratch.width = Math.max(1, Math.ceil((width + pad * 2) / step));
  blurScratch.height = Math.max(1, Math.ceil((height + pad * 2) / step));
  const shrink = blurScratch.getContext("2d");
  if (!shrink) return;
  shrink.imageSmoothingEnabled = true;
  shrink.imageSmoothingQuality = "high";
  shrink.drawImage(picture, x - pad, y - pad, width + pad * 2, height + pad * 2, 0, 0, blurScratch.width, blurScratch.height);
  context.save();
  context.beginPath();
  context.rect(x, y, width, height);
  context.clip();
  context.imageSmoothingEnabled = true;
  context.imageSmoothingQuality = "high";
  context.drawImage(blurScratch, 0, 0, blurScratch.width, blurScratch.height, x - pad, y - pad, width + pad * 2, height + pad * 2);
  context.restore();
}

function drawSpotlights(context: CanvasRenderingContext2D, items: readonly Annotation[], clip: PixelRect | null) {
  const area = clip ?? { x: 0, y: 0, width: context.canvas.width, height: context.canvas.height };
  context.save();
  context.beginPath();
  context.rect(area.x, area.y, area.width, area.height);
  for (const item of items) {
    if (item.kind !== "spotlight") continue;
    const rect = normalizedRect(item.from, item.to);
    context.rect(rect.x, rect.y, rect.width, rect.height);
  }
  context.fillStyle = SPOTLIGHT_DIM;
  context.fill("evenodd");
  context.restore();
}

function drawOne(context: CanvasRenderingContext2D, item: Annotation, picture: CanvasImageSource | null) {
  context.save();
  context.lineCap = "round";
  context.lineJoin = "round";
  switch (item.kind) {
    case "rect": {
      const rect = normalizedRect(item.from, item.to);
      fillShape(context, item.fill, item.color, () => context.fillRect(rect.x, rect.y, rect.width, rect.height));
      context.strokeStyle = item.color;
      context.lineWidth = item.width;
      context.strokeRect(rect.x, rect.y, rect.width, rect.height);
      break;
    }
    case "ellipse": {
      const rect = normalizedRect(item.from, item.to);
      context.beginPath();
      context.ellipse(rect.x + rect.width / 2, rect.y + rect.height / 2, rect.width / 2, rect.height / 2, 0, 0, Math.PI * 2);
      fillShape(context, item.fill, item.color, () => context.fill());
      context.strokeStyle = item.color;
      context.lineWidth = item.width;
      context.stroke();
      break;
    }
    case "arrow": {
      const { tip, left, right, base } = arrowGeometry(item.from, item.to, item.width);
      context.strokeStyle = item.color;
      context.fillStyle = item.color;
      context.lineWidth = item.width;
      strokePath(context, [item.from, base]);
      context.beginPath();
      context.moveTo(tip.x, tip.y);
      context.lineTo(left.x, left.y);
      context.lineTo(right.x, right.y);
      context.closePath();
      context.fill();
      break;
    }
    case "line":
      context.strokeStyle = item.color;
      context.lineWidth = item.width;
      strokePath(context, [item.from, item.to]);
      break;
    case "blur":
      if (picture) drawBlur(context, picture, normalizedRect(item.from, item.to), blurRadius(item.width));
      break;
    case "spotlight":
      break;
    case "magnify":
      drawMagnifier(context, picture, item);
      break;
    case "pen":
    case "highlighter":
      context.strokeStyle = item.color;
      context.lineWidth = item.width;
      if (item.kind === "highlighter") context.globalAlpha = HIGHLIGHTER_ALPHA;
      strokePath(context, item.points);
      break;
    case "mosaic":
      if (picture) drawMosaic(context, picture, normalizedRect(item.from, item.to), mosaicBlock(item.width));
      break;
    case "text":
      context.fillStyle = item.color;
      context.font = `600 ${item.size}px ${ANNOTATION_FONT}`;
      context.textBaseline = "top";
      if (item.box) drawTextBox(context, item);
      item.text.split("\n").forEach((line, index) => context.fillText(line, item.at.x, item.at.y + index * item.size * TEXT_LINE_HEIGHT));
      break;
    case "cover":
      drawCover(context, item);
      break;
    case "number": {
      context.fillStyle = item.color;
      context.beginPath();
      context.arc(item.at.x, item.at.y, item.size, 0, Math.PI * 2);
      context.fill();
      context.fillStyle = textOn(item.color);
      context.font = `700 ${item.size * 1.1}px ${ANNOTATION_FONT}`;
      context.textAlign = "center";
      context.textBaseline = "middle";
      context.fillText(String(item.value), item.at.x, item.at.y + item.size * 0.06);
      break;
    }
  }
  context.restore();
}

export function drawAnnotations(
  context: CanvasRenderingContext2D,
  items: readonly Annotation[],
  picture: CanvasImageSource | null,
  clip: PixelRect | null,
) {
  context.save();
  if (clip) {
    context.beginPath();
    context.rect(clip.x, clip.y, clip.width, clip.height);
    context.clip();
  }
  const firstSpot = items.findIndex((item) => item.kind === "spotlight");
  items.forEach((item, index) => {
    if (index === firstSpot) drawSpotlights(context, items, clip);
    drawOne(context, item, picture);
  });
  context.restore();
}

export function composeArea(picture: HTMLCanvasElement, area: PixelRect, selection: PixelRect, items: readonly Annotation[]): ImageData | null {
  if (area.width < 1 || area.height < 1) return null;
  const canvas = document.createElement("canvas");
  canvas.width = area.width;
  canvas.height = area.height;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return null;
  context.translate(-area.x, -area.y);
  context.drawImage(picture, area.x, area.y, area.width, area.height, area.x, area.y, area.width, area.height);
  drawAnnotations(context, items, picture, selection);
  const result = context.getImageData(0, 0, area.width, area.height);
  canvas.width = 0;
  canvas.height = 0;
  return result;
}
