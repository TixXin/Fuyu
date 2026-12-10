import { MOTION_SLOW_MS } from "../../../lib/theme/motionTokens.ts";
import type { NotchRingLook } from "../../../lib/settings/notchRingSettings.ts";
import { ringColor } from "./ringPlan.ts";

export const SPACE_SWEEP_MS = MOTION_SLOW_MS * 2;

export type SpaceDirection = "left" | "right" | null;
export type SpaceSweep = { key: number; direction: SpaceDirection };

export type SweepLayer = {
  path: "ring" | "left" | "right";
  width: number;
  opacity: number;
  paint: "solid" | "white";
  blur: boolean;
  animation: "flash" | "comet" | "fall";
};

export type SweepPlan = { color: string; mirror: boolean; layers: SweepLayer[] };

export function spaceSweepPlan(look: NotchRingLook, { direction, accent, motion }: { direction: SpaceDirection; accent: string; motion: boolean }): SweepPlan {
  const t = look.width;
  const k = look.intensity / 100;
  const layers: SweepLayer[] = [{ path: "ring", width: t, opacity: 0.25 + k * 0.35, paint: "solid", blur: false, animation: "flash" }];
  if (motion) {
    const paths = direction === null ? (["left", "right"] as const) : (["ring"] as const);
    const animation = direction === null ? "fall" : "comet";
    for (const path of paths) {
      layers.push({ path, width: t * 5, opacity: k, paint: "solid", blur: true, animation });
      layers.push({ path, width: t * 1.5, opacity: 1, paint: "white", blur: false, animation });
    }
  }
  return { color: ringColor(look, accent), mirror: direction === "left", layers };
}
