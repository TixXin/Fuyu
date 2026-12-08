export type ImageCover = {
  color: string;
  background: string;
  text: string;
  size: number;
  from: { x: number; y: number };
  to: { x: number; y: number };
};

export const COVER_LINE_HEIGHT = 1.2;
export const COVER_FONT = '"Microsoft YaHei UI", "Segoe UI", -apple-system, BlinkMacSystemFont, "PingFang SC", sans-serif';

const FIT_STEP = 0.9;
const MIN_FONT = 8;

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

export function drawCover(context: CanvasRenderingContext2D, item: ImageCover, font = COVER_FONT) {
  const x = Math.min(item.from.x, item.to.x);
  const y = Math.min(item.from.y, item.to.y);
  const width = Math.abs(item.to.x - item.from.x);
  const height = Math.abs(item.to.y - item.from.y);
  context.fillStyle = item.background;
  context.fillRect(x, y, width, height);
  const pad = Math.max(1, Math.round(item.size * 0.1));
  const measure = (text: string, size: number) => {
    context.font = `${size}px ${font}`;
    return context.measureText(text).width;
  };
  const { size, lines } = fitText(measure, item.text, width - pad * 2, height - pad * 2, item.size);
  context.font = `${size}px ${font}`;
  context.fillStyle = item.color;
  context.textBaseline = "top";
  const step = size * COVER_LINE_HEIGHT;
  const top = y + Math.max(pad, (height - lines.length * step) / 2) + (step - size) / 2;
  lines.forEach((line, index) => context.fillText(line, x + pad, top + index * step));
}

export function drawCovers(context: CanvasRenderingContext2D, covers: readonly ImageCover[], font = COVER_FONT) {
  for (const cover of covers) {
    context.save();
    drawCover(context, cover, font);
    context.restore();
  }
}
