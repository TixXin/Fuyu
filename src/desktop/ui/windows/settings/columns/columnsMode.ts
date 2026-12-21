export type ColumnsMode = "wide" | "compact" | "narrow";

const WIDE_FROM = 940;
const COMPACT_FROM = 760;

export function columnsModeFor(width: number): ColumnsMode {
  if (width >= WIDE_FROM) return "wide";
  return width >= COMPACT_FROM ? "compact" : "narrow";
}
