export type SparkGeometry = { line: string; area: string; last: { x: number; y: number } | null; min: number; max: number; top: number; yOf: (value: number) => number };

const HEADROOM = 1.15;

export function sparkGeometry(values: readonly number[], width: number, height: number, slots: number, floorTop = 0): SparkGeometry {
  const min = values.length > 0 ? Math.min(...values) : 0;
  const max = values.length > 0 ? Math.max(...values) : 0;
  const top = Math.max(max * HEADROOM, floorTop * HEADROOM, 1);
  const yOf = (value: number) => round(height - (Math.max(value, 0) / top) * height);
  if (values.length === 0) return { line: "", area: "", last: null, min, max, top, yOf };
  const step = width / Math.max(slots - 1, 1);
  const offset = width - step * (values.length - 1);
  const points = values.map((value, index) => ({ x: round(offset + step * index), y: yOf(value) }));
  const line = points.map((point, index) => `${index === 0 ? "M" : "L"}${point.x} ${point.y}`).join(" ");
  const first = points[0];
  const last = points[points.length - 1];
  const area = `${line} L${last.x} ${height} L${first.x} ${height} Z`;
  return { line, area, last, min, max, top, yOf };
}

export function shares(parts: readonly number[]): number[] {
  const total = parts.reduce((sumOf, part) => sumOf + Math.max(part, 0), 0);
  if (total <= 0) return parts.map(() => 0);
  return parts.map((part) => Math.max(part, 0) / total);
}

function round(value: number) {
  return Math.round(value * 10) / 10;
}
