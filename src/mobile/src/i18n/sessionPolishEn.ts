import type { sessionPolishZh } from "./sessionPolishZh.ts";

export const sessionPolishEn: Record<keyof typeof sessionPolishZh, string> = {
  composerStopSent: "Stop requested. Waiting for the agent to stop…",
  composerStopOldDesktop: "Fuyu on your computer is too old. Update it to stop a session from your phone.",
  composerStopOffline: "Stop (computer offline)",
  composerStopCooling: "Stop (wait a moment)",
};
