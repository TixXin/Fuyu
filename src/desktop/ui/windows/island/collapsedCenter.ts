import type { CollapsedCenterConflict } from "../../lib/settings/types";

export const COEXIST_MIN_BAR_WIDTH = 440;

export type CenterResolution<Unit> = {
  leftUnits: readonly Unit[];
  centerUnits: readonly Unit[];
  rightUnits: readonly Unit[];
  coexist: boolean;
  centerShownAsBar: boolean;
};

export function resolveCenterUnits<Unit>({
  notch,
  hasStrongInterrupt,
  hasSummaryText,
  conflict,
  coexistFits,
  left,
  center,
  right,
}: {
  notch: boolean;
  hasStrongInterrupt: boolean;
  hasSummaryText: boolean;
  conflict: CollapsedCenterConflict;
  coexistFits: boolean;
  left: readonly Unit[];
  center: readonly Unit[];
  right: readonly Unit[];
}): CenterResolution<Unit> {
  if (notch) {
    return { leftUnits: left, centerUnits: [], rightUnits: [...center, ...right], coexist: false, centerShownAsBar: center.length > 0 };
  }
  if (center.length === 0) {
    return { leftUnits: left, centerUnits: [], rightUnits: right, coexist: false, centerShownAsBar: false };
  }
  if (!hasStrongInterrupt && !hasSummaryText) {
    return { leftUnits: left, centerUnits: center, rightUnits: right, coexist: false, centerShownAsBar: true };
  }
  if (hasStrongInterrupt) {
    return { leftUnits: left, centerUnits: [], rightUnits: right, coexist: false, centerShownAsBar: false };
  }
  if (conflict === "left") {
    return { leftUnits: [...left, ...center], centerUnits: [], rightUnits: right, coexist: false, centerShownAsBar: true };
  }
  if (conflict === "right" || (conflict === "coexist" && !coexistFits)) {
    return { leftUnits: left, centerUnits: [], rightUnits: [...center, ...right], coexist: false, centerShownAsBar: true };
  }
  if (conflict === "coexist" && coexistFits) {
    return { leftUnits: left, centerUnits: center, rightUnits: right, coexist: true, centerShownAsBar: true };
  }
  return { leftUnits: left, centerUnits: [], rightUnits: right, coexist: false, centerShownAsBar: false };
}
