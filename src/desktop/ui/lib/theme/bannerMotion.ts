import { islandMotionTiming } from "./islandMotion.ts";
import { MOTION_BASE_MS, MOTION_EASE, MOTION_EASE_OUT, MOTION_FAST_MS } from "./motionTokens.ts";
import { DEFAULT_ISLAND_MOTION_SPEED } from "../settings/settingsLimits.ts";
import type { IslandBounce, IslandMotion } from "../settings/types";

export type BannerMotionMode = "linked" | "fade";
export type BannerShellPhase = "idle" | "bulge" | "retract" | "settle";

export type BannerShellMotion = {
  bulgeX: number;
  bulgeY: number;
  heightMs: number;
  heightEase: string;
  widthMs: number;
  widthEase: string;
};

export type BannerMotionPlan = {
  mode: BannerMotionMode;
  bulgeMs: number;
  enterMs: number;
  exitMs: number;
  retractBulgeDelayMs: number;
  retractBulgeMs: number;
  settleMs: number;
  fallbackPadMs: number;
  bannerStyle: Readonly<Record<string, string>>;
  shell: Readonly<Record<Exclude<BannerShellPhase, "idle">, BannerShellMotion>> | null;
};

export type BannerShellStyle = {
  className: string;
  vars: Readonly<Record<string, string>>;
};

export function resolveBannerMotion(
  motion: IslandMotion,
  reducedMotion = false,
  bounce: IslandBounce = "regular",
  speed = DEFAULT_ISLAND_MOTION_SPEED,
): BannerMotionPlan {
  if (motion === "none" || reducedMotion) {
    return {
      mode: "fade",
      bulgeMs: 0,
      enterMs: MOTION_BASE_MS,
      exitMs: MOTION_FAST_MS,
      retractBulgeDelayMs: 0,
      retractBulgeMs: 0,
      settleMs: 0,
      fallbackPadMs: 0,
      bannerStyle: {
        "--banner-fade-in-duration": `${MOTION_BASE_MS}ms`,
        "--banner-fade-out-duration": `${MOTION_FAST_MS}ms`,
      },
      shell: null,
    };
  }

  const open = islandMotionTiming(motion, "open", false, bounce, speed);
  const close = islandMotionTiming(motion, "close", false, bounce, speed);
  const speedFactor = Math.max(1, Number.isFinite(speed) ? speed : DEFAULT_ISLAND_MOTION_SPEED);
  const minBulgeMs = Math.round(MOTION_FAST_MS / speedFactor);
  const minSurfaceMs = Math.round(MOTION_BASE_MS / speedFactor);
  const bulgeMs = Math.max(minBulgeMs, Math.round(open.height * 0.34));
  const bulgeWidthMs = Math.max(minBulgeMs, Math.round(open.width * 0.34));
  const detachDelayMs = Math.round(bulgeMs * 0.42);
  const surfaceInMs = Math.max(minSurfaceMs, Math.round(open.height * 0.64));
  const enterMs = detachDelayMs + surfaceInMs;
  const contentLead = Math.round(surfaceInMs * 0.24);
  const contentInDelayMs = detachDelayMs + contentLead;
  const contentInMs = Math.min(MOTION_BASE_MS, Math.max(minBulgeMs, surfaceInMs - contentLead));
  const bridgeInDelayMs = Math.round(detachDelayMs * 0.65);
  const bridgeInMs = Math.max(minBulgeMs, Math.round(surfaceInMs * 0.78));
  const surfaceOutMs = Math.max(minSurfaceMs, Math.round(close.height * 0.65));
  const contentOutMs = Math.min(MOTION_FAST_MS, Math.max(minBulgeMs, Math.round(surfaceOutMs * 0.48)));
  const bridgeOutDelayMs = Math.round(surfaceOutMs * 0.22);
  const bridgeOutMs = Math.max(minBulgeMs, Math.round(surfaceOutMs * 0.72));
  const retractBulgeDelayMs = Math.round(surfaceOutMs * 0.35);
  const retractBulgeMs = Math.max(Math.round(minBulgeMs * 0.75), Math.round(surfaceOutMs * 0.45));
  const retractWidthMs = Math.max(Math.round(minBulgeMs * 0.75), Math.round(close.width * 0.45));
  const settleMs = Math.max(minSurfaceMs, Math.round(close.height * 0.72));
  const settleWidthMs = Math.max(minSurfaceMs, Math.round(close.width * 0.72));

  return {
    mode: "linked",
    bulgeMs,
    enterMs,
    exitMs: surfaceOutMs,
    retractBulgeDelayMs,
    retractBulgeMs,
    settleMs,
    fallbackPadMs: minBulgeMs,
    bannerStyle: {
      "--banner-surface-in-duration": `${surfaceInMs}ms`,
      "--banner-surface-in-delay": `${detachDelayMs}ms`,
      "--banner-surface-in-ease": MOTION_EASE_OUT,
      "--banner-surface-out-duration": `${surfaceOutMs}ms`,
      "--banner-surface-out-ease": MOTION_EASE,
      "--banner-content-in-duration": `${contentInMs}ms`,
      "--banner-content-in-delay": `${contentInDelayMs}ms`,
      "--banner-content-out-duration": `${contentOutMs}ms`,
      "--banner-bridge-in-duration": `${bridgeInMs}ms`,
      "--banner-bridge-in-delay": `${bridgeInDelayMs}ms`,
      "--banner-bridge-out-duration": `${bridgeOutMs}ms`,
      "--banner-bridge-out-delay": `${bridgeOutDelayMs}ms`,
    },
    shell: {
      bulge: {
        bulgeX: 8,
        bulgeY: 10,
        heightMs: bulgeMs,
        heightEase: open.heightEase,
        widthMs: bulgeWidthMs,
        widthEase: open.widthEase,
      },
      retract: {
        bulgeX: 6,
        bulgeY: 6,
        heightMs: retractBulgeMs,
        heightEase: open.heightEase,
        widthMs: retractWidthMs,
        widthEase: open.widthEase,
      },
      settle: {
        bulgeX: 0,
        bulgeY: 0,
        heightMs: settleMs,
        heightEase: close.heightEase,
        widthMs: settleWidthMs,
        widthEase: close.widthEase,
      },
    },
  };
}

export function bannerShellStyle(plan: BannerMotionPlan, shellPhase: BannerShellPhase): BannerShellStyle | null {
  if (!plan.shell || shellPhase === "idle") return null;
  const current = plan.shell[shellPhase];
  return {
    className: `stage--banner-motion stage--banner-${shellPhase}`,
    vars: {
      "--island-banner-bulge-x": `${current.bulgeX}px`,
      "--island-banner-bulge-y": `${current.bulgeY}px`,
      "--island-banner-shell-height": `${current.heightMs}ms`,
      "--island-banner-shell-height-ease": current.heightEase,
      "--island-banner-shell-width": `${current.widthMs}ms`,
      "--island-banner-shell-width-ease": current.widthEase,
    },
  };
}
