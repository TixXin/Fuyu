import { MEETING_LOOKAHEAD_MS, type TrayAgents, type TrayMedia, type TrayMeeting } from "../../features/plugin-kernel/trayRegistry.ts";
import type { IslandSettings } from "../../lib/settings/types";
import { resolveThemeColors, surfaceThemeColors } from "../../lib/theme/themeMode.ts";
import { isLightIsland } from "../../utils/color.ts";

export { MEETING_LOOKAHEAD_MS };
export type { TrayAgents, TrayMedia, TrayMeeting };

export function meetingStartsIn(meeting: TrayMeeting, now: number): { kind: "now" } | { kind: "minutes" | "hours"; value: number } {
  const ms = meeting.startMs - now;
  if (ms <= 0) return { kind: "now" };
  const minutes = Math.ceil(ms / 60000);
  return minutes < 60 ? { kind: "minutes", value: minutes } : { kind: "hours", value: Math.round(minutes / 60) };
}

export function clockRange(meeting: TrayMeeting, locale: string) {
  const format = new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", hour12: false });
  return `${format.format(meeting.startMs)}–${format.format(meeting.endMs)}`;
}

export function islandMenuLight(settings: IslandSettings, systemDark: boolean, notch = false): boolean {
  if (notch || settings.islandForm === "notch") return false;
  const resolved = resolveThemeColors(settings, systemDark);
  return isLightIsland(surfaceThemeColors(resolved, "collapsed").islandBackgroundColor);
}
