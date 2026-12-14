export const FONT_SCALE_MOCK = 1.15;
export const FONT_SCALE_BADGE = 1.25;
export const FONT_SCALE_CAPSULE = 1.3;
export const FONT_SCALE_TITLE = 1.35;
export const FONT_SCALE_CONTROL = 1.4;
export const FONT_SCALE_COMPACT_BODY = 1.5;
export const FONT_SCALE_SINGLE_COL = 1.45;

export function isLargeFontScale(fontScale: number): boolean {
  return Number.isFinite(fontScale) && fontScale >= FONT_SCALE_SINGLE_COL;
}
