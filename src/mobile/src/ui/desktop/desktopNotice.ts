import type { Tier } from "../../core/desktopView.ts";

export type DesktopNoticeLike = { kind: "info" | "warn" | "error"; key: string };

export function shouldShowDesktopNotice(tier: Tier, notice: DesktopNoticeLike | null): boolean {
  if (!notice) return false;
  if (tier === "stopped" && (notice.key === "dvStoppedNotice" || notice.key === "STOPPED")) return false;
  return true;
}
