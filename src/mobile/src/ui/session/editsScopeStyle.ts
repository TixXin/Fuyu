import type { Palette } from "../../theme/tokens.ts";

export function scopeSegmentColors(palette: Palette, selected: boolean): { backgroundColor: string; color: string; fontWeight: "600" | "700" } {
  return selected
    ? { backgroundColor: palette.fill, color: palette.text, fontWeight: "700" }
    : { backgroundColor: palette.background, color: palette.text, fontWeight: "600" };
}
