export type SevenMode = "wide" | "compact" | "narrow";

const WIDE_FROM = 940;
const COMPACT_FROM = 760;

export function sevenModeFor(width: number): SevenMode {
  if (width >= WIDE_FROM) return "wide";
  return width >= COMPACT_FROM ? "compact" : "narrow";
}
