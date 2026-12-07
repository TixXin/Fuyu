import { textOn, type CoverAnnotation } from "./annotations.ts";
import { lineText, type OcrWord } from "./redact.ts";
import { hexColor, type PixelRect } from "./selection.ts";

export type TranslationBlock = { text: string; rect: PixelRect; size: number };
export type PicturePixels = { width: number; height: number; data: Uint8ClampedArray };

type Line = { text: string; left: number; top: number; right: number; bottom: number };

const WIDE = /[⺀-鿿가-힯豈-﫿︰-﹏＀-￯]/;
const ITEM = /^(?:[•·\-*–—●○■□▪✓✔>#]|\d{1,3}[.、)）]|[(（]\d)/;
const MAX_GAP = 0.8;
const MAX_INDENT = 3;
const MAX_SHORTER = 2;
const MIN_WIDTH = 10;
const FIT_STEP = 0.9;
const MIN_FONT = 8;
export const COVER_LINE_HEIGHT = 1.2;

function lineOf(words: readonly OcrWord[]): Line | null {
  const kept = words.filter((word) => word.text.trim().length > 0);
  if (kept.length === 0) return null;
  return {
    text: lineText(kept.map((word) => ({ ...word, text: word.text.trim() }))).text,
    left: Math.min(...kept.map((word) => word.x)),
    top: Math.min(...kept.map((word) => word.y)),
    right: Math.max(...kept.map((word) => word.x + word.width)),
    bottom: Math.max(...kept.map((word) => word.y + word.height)),
  };
}

function continues(prev: Line, next: Line, height: number): boolean {
  const gap = next.top - prev.bottom;
  const indent = prev.left - next.left;
  return gap >= -0.3 * height
    && gap <= MAX_GAP * height
    && indent >= -height
    && indent <= MAX_INDENT * height
    && prev.right - prev.left >= MIN_WIDTH * height
    && prev.right >= next.right - MAX_SHORTER * height
    && !ITEM.test(next.text);
}

function glue(text: string, next: string): string {
  if (/[A-Za-z]-$/.test(text) && /^[a-z]/.test(next)) return text.slice(0, -1) + next;
  return WIDE.test(text.slice(-1)) || WIDE.test(next.charAt(0)) ? text + next : `${text} ${next}`;
}

export function translationBlocks(lines: readonly (readonly OcrWord[])[]): TranslationBlock[] {
  const parsed = lines.map(lineOf).filter((line): line is Line => line !== null);
  const heights = parsed.map((line) => line.bottom - line.top).sort((a, b) => a - b);
  const height = Math.max(1, heights[Math.floor(heights.length / 2)] ?? 1);
  const groups: { text: string; lines: Line[] }[] = [];
  parsed.forEach((line, index) => {
    const last = groups[groups.length - 1];
    if (index > 0 && last && continues(parsed[index - 1], line, height)) {
      last.text = glue(last.text, line.text);
      last.lines.push(line);
    } else {
      groups.push({ text: line.text, lines: [line] });
    }
  });
  return groups.map(({ text, lines: members }) => {
    const size = members.reduce((sum, line) => sum + line.bottom - line.top, 0) / members.length;
    const pad = Math.max(2, Math.round(size * 0.15));
    const left = Math.floor(Math.min(...members.map((line) => line.left)) - pad);
    const top = Math.floor(Math.min(...members.map((line) => line.top)) - pad);
    const right = Math.ceil(Math.max(...members.map((line) => line.right)) + pad);
    const bottom = Math.ceil(Math.max(...members.map((line) => line.bottom)) + pad);
    return { text, size, rect: { x: left, y: top, width: right - left, height: bottom - top } };
  });
}

export function edgeColor(picture: PicturePixels, rect: PixelRect): string {
  const buckets = new Map<number, { count: number; red: number; green: number; blue: number }>();
  const sample = (x: number, y: number) => {
    if (x < 0 || y < 0 || x >= picture.width || y >= picture.height) return;
    const at = (y * picture.width + x) * 4;
    const [red, green, blue] = [picture.data[at], picture.data[at + 1], picture.data[at + 2]];
    const key = ((red >> 4) << 8) | ((green >> 4) << 4) | (blue >> 4);
    const bucket = buckets.get(key) ?? { count: 0, red: 0, green: 0, blue: 0 };
    buckets.set(key, { count: bucket.count + 1, red: bucket.red + red, green: bucket.green + green, blue: bucket.blue + blue });
  };
  const right = rect.x + rect.width;
  const bottom = rect.y + rect.height;
  for (let x = rect.x; x <= right; x += 1) {
    sample(x, rect.y);
    sample(x, bottom);
  }
  for (let y = rect.y; y <= bottom; y += 1) {
    sample(rect.x, y);
    sample(right, y);
  }
  let best: { count: number; red: number; green: number; blue: number } | null = null;
  for (const bucket of buckets.values()) if (!best || bucket.count > best.count) best = bucket;
  if (!best) return "#FFFFFF";
  return hexColor(Math.round(best.red / best.count), Math.round(best.green / best.count), Math.round(best.blue / best.count));
}

function tokens(text: string): string[] {
  return text.match(/[⺀-鿿가-힯豈-﫿︰-﹏＀-￯]|[^\s⺀-鿿가-힯豈-﫿︰-﹏＀-￯]+|\s+/g) ?? [];
}

export function wrapText(measure: (text: string) => number, text: string, width: number): string[] {
  const lines: string[] = [];
  let current = "";
  for (const token of tokens(text)) {
    if (/^\s+$/.test(token)) {
      if (current) current += " ";
      continue;
    }
    const next = current + token;
    if (!current.trim() || measure(next.trimEnd()) <= width) current = next;
    else {
      lines.push(current.trimEnd());
      current = token;
    }
  }
  if (current.trim()) lines.push(current.trimEnd());
  return lines;
}

export function fitText(measure: (text: string, size: number) => number, text: string, width: number, height: number, start: number) {
  const smallest = Math.max(MIN_FONT, start * 0.4);
  let size = Math.max(smallest, start);
  for (;;) {
    const lines = wrapText((line) => measure(line, size), text, width);
    if (lines.length * size * COVER_LINE_HEIGHT <= height || size <= smallest) return { size, lines };
    size = Math.max(smallest, size * FIT_STEP);
  }
}

export function splitTranslation(count: number, translated: string): string[] | null {
  const parts = translated.split(/\r?\n/).map((part) => part.trim()).filter((part) => part.length > 0);
  return parts.length === count ? parts : null;
}

export function coversFor(blocks: readonly TranslationBlock[], translated: readonly string[], picture: PicturePixels | null): CoverAnnotation[] {
  return blocks.flatMap((block, index) => {
    const text = translated[index]?.trim();
    if (!text) return [];
    const background = picture ? edgeColor(picture, block.rect) : "#FFFFFF";
    const { x, y, width, height } = block.rect;
    return [{ kind: "cover" as const, color: textOn(background), background, text, size: block.size, from: { x, y }, to: { x: x + width, y: y + height } }];
  });
}
