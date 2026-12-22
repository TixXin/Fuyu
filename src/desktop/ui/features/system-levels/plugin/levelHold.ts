import type { LevelChange, SystemLevels } from "../api";

export function createLevelHold(settleMs: number, now: () => number = () => performance.now()) {
  let dragging = false;
  let until = 0;
  const touch = () => {
    until = now() + settleMs;
  };
  return {
    touch,
    drag(next: boolean) {
      dragging = next;
      touch();
    },
    held: () => dragging || now() < until,
  };
}

export type LevelHold = ReturnType<typeof createLevelHold>;

export function applyLevelChange(
  current: SystemLevels | null,
  change: LevelChange,
  volume: Pick<LevelHold, "held">,
  brightness: Pick<LevelHold, "held">,
): SystemLevels {
  const base = current ?? { volume: null, muted: false, brightness: null, brightnessSettable: false };
  if (change.kind === "volume") return volume.held() ? { ...base, muted: change.muted } : { ...base, volume: change.level, muted: change.muted };
  return brightness.held() ? base : { ...base, brightness: change.level };
}
