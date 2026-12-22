type Rgba = [number, number, number, number];

const canvas = document.createElement("canvas");
canvas.width = 1;
canvas.height = 1;
const paint = canvas.getContext("2d", { willReadFrequently: true })!;

export function rgba(color: string): Rgba {
  paint.clearRect(0, 0, 1, 1);
  paint.fillStyle = "rgba(0, 0, 0, 0)";
  paint.fillStyle = color;
  paint.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = paint.getImageData(0, 0, 1, 1).data;
  return [r, g, b, a / 255];
}

export const over = (top: Rgba, bottom: Rgba): Rgba => [0, 1, 2].map((at) => top[at] * top[3] + bottom[at] * (1 - top[3])).concat(1) as Rgba;

export function backdrop(element: Element): Rgba {
  const layers: Rgba[] = [];
  for (let node: Element | null = element; node; node = node.parentElement) {
    const layer = rgba(getComputedStyle(node).backgroundColor);
    if (layer[3] > 0) layers.push(layer);
    if (layer[3] >= 1) break;
  }
  return layers.reduceRight<Rgba>((below, layer) => over(layer, below), [255, 255, 255, 1]);
}

const luminance = ([r, g, b]: Rgba) => {
  const channel = (value: number) => {
    const v = value / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
};

export function contrast(ink: string | Rgba, under: Rgba): number {
  const top = over(typeof ink === "string" ? rgba(ink) : ink, under);
  const [light, dark] = [luminance(top), luminance(under)].sort((a, b) => b - a);
  return (light + 0.05) / (dark + 0.05);
}

export function textContrast(element: Element): number {
  return contrast(getComputedStyle(element).color, backdrop(element));
}
