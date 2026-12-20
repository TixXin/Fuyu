import type { keepAwakeZh } from "./keepAwakeZh.ts";

export const keepAwakeEn: Record<keyof typeof keepAwakeZh, string> = {
  pcOfflineSleepBody: "The computer may be asleep, turned off, or on another network. To stop it from sleeping while an AI agent is running, open Fuyu on your computer: Settings › AI Agent › Keep awake.",
  pcOfflineSleepBanner: "The computer may be asleep or turned off. Showing the last data it sent. You can prevent sleep while agents run in Fuyu on your computer: Settings › AI Agent › Keep awake.",
  pcKeepAwakeBadge: "Staying awake",
  pcKeepAwakeBadgeA11y: "Computer is staying awake. Tap for details",
  pcKeepAwakeDialogTitle: "Computer is staying awake",
  pcKeepAwakeDialogBody: "This computer will not sleep automatically right now (the screen can still turn off). Normal sleep returns once agents finish, your phone disconnects, or Fuyu exits. Adjust this in Fuyu on your computer: Settings › AI Agent › Keep awake.",
  pcKeepAwakeDialogOk: "Got it",
};
