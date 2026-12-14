export type IslandStageAlign = {
  anchorX: number;
  anchorY: number;
  workLeft: number;
  workTop: number;
  workWidth: number;
  workHeight: number;
  clampX: boolean;
  clampY: boolean;
};

export const STAGE_ALIGN_VARIABLE_NAMES = [
  "--island-anchor-offset-x",
  "--island-anchor-offset-y",
  "--island-work-left",
  "--island-work-right",
  "--island-work-top",
  "--island-work-bottom",
  "--island-work-width",
  "--island-work-height",
] as const;

function finite(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value);
}

function clampCss(min: number, value: number, max: number): number {
  return Math.max(min, Math.min(value, max));
}

export function stageAlignVariables(align: IslandStageAlign | null | undefined): Record<string, string> {
  if (!align || typeof align !== "object") return {};
  const out: Record<string, string> = {};
  if (finite(align.anchorX)) out["--island-anchor-offset-x"] = `${align.anchorX}px`;
  if (finite(align.anchorY)) out["--island-anchor-offset-y"] = `${align.anchorY}px`;
  if (finite(align.workWidth) && align.workWidth > 0) {
    out["--island-work-width"] = `${align.workWidth}px`;
    if (align.clampX && finite(align.workLeft)) {
      out["--island-work-left"] = `${align.workLeft}px`;
      out["--island-work-right"] = `${align.workLeft + align.workWidth}px`;
    }
  }
  if (finite(align.workHeight) && align.workHeight > 0) {
    out["--island-work-height"] = `${align.workHeight}px`;
    if (align.clampY && finite(align.workTop)) {
      out["--island-work-top"] = `${align.workTop}px`;
      out["--island-work-bottom"] = `${align.workTop + align.workHeight}px`;
    }
  }
  return out;
}

export function applyStageAlignToStyle(
  style: { setProperty: (name: string, value: string) => void; removeProperty: (name: string) => void },
  align: IslandStageAlign | null | undefined,
) {
  const vars = stageAlignVariables(align);
  for (const name of STAGE_ALIGN_VARIABLE_NAMES) {
    const value = vars[name];
    if (value !== undefined) style.setProperty(name, value);
    else style.removeProperty(name);
  }
}

export type ShellStageBoxInput = {
  stageWidth: number;
  shellWidth: number;
  shellHeight: number;
  devicePixel?: number;
  align?: IslandStageAlign | null;
};

export function resolveShellBoxInStage({
  stageWidth,
  shellWidth,
  shellHeight,
  devicePixel = 1,
  align = null,
}: ShellStageBoxInput) {
  const step = devicePixel > 0 && Number.isFinite(devicePixel) ? devicePixel : 1;
  const snap = (value: number) => Math.round(value / step) * step;
  const edge = snap((stageWidth - shellWidth) / 2);
  const span = stageWidth - 2 * edge;
  const anchorX = align && finite(align.anchorX) ? align.anchorX : 0;
  const anchorY = align && finite(align.anchorY) ? align.anchorY : 0;
  const rawShift =
    align && align.clampX && finite(align.workLeft) && finite(align.workWidth) && align.workWidth > 0
      ? clampCss(align.workLeft - edge, anchorX, align.workLeft + align.workWidth - edge - span)
      : anchorX;
  const shift = snap(rawShift);
  const rawTop =
    align && align.clampY && finite(align.workTop) && finite(align.workHeight) && align.workHeight > 0
      ? clampCss(align.workTop, anchorY, align.workTop + align.workHeight - shellHeight)
      : anchorY;
  const top = snap(rawTop);
  const left = Math.max(0, edge + shift);
  const right = Math.max(0, edge - shift);
  return {
    left,
    right,
    top,
    width: stageWidth - left - right,
    height: shellHeight,
  };
}
