import type { Palette } from "../../theme/tokens.ts";

export function scopeSegmentColors(palette: Palette, selected: boolean): { backgroundColor: string; borderColor: string; color: string; fontWeight: "600" | "700" } {
  return selected
    ? { backgroundColor: palette.fill, borderColor: palette.text, color: palette.text, fontWeight: "700" }
    : { backgroundColor: palette.background, borderColor: palette.textMuted, color: palette.text, fontWeight: "600" };
}
