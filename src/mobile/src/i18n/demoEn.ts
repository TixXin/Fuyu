import type { demoZh } from "./demoZh.ts";

export const demoEn: Record<keyof typeof demoZh, string> = {
  homeRevokedTitle: "Pairing removed",
  homeRepairAction: "Pair again",
  multiAllOfflineCachedBody: "You're viewing the last synced list. Make sure Fuyu is open and online on your computers, then reconnect below.",
  multiAllOfflineSomeRevokedBody: "{count} computer(s) removed this phone, and the rest are offline. Reconnect below or manage computers to pair again.",
  demoBannerText: "Demo mode · not your computer",
  demoExit: "Exit",
  demoExitLabel: "Exit demo mode",
  demoModeTitle: "Demo mode",
  demoModeEnter: "Try demo mode",
  demoModeEnterHint: "Explore every screen with sample data, no computer needed",
  demoModeActiveHint: "Using built-in sample data. Offline and separate from your real computers.",
  demoModeExit: "Exit demo mode",
  demoStatusPill: "Sample data",
  demoNotAvailable: "Not available in demo mode. Connect your computer to use this.",
};
