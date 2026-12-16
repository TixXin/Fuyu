import type { usageExtraZh } from "./usageExtraZh.ts";

export const usageExtraEn: Record<keyof typeof usageExtraZh, string> = {
  usageWindowMonth: "Monthly",
  usageWindowThirdParty5h: "Other models · 5-hour",
  usageWindowThirdParty7d: "Other models · Weekly",
  usageWindowCursorAuto: "Auto mode",
  usageWindowCursorApi: "On-demand",
  usageWindowMcpMonth: "Tools · Monthly",
  usageBalanceLabel: "Balance",
  usageBalanceDepleted: "Out of balance",
  usageBalanceBreakdown: "Topped up {toppedUp} · Bonus {granted}",
  usageCreditsLine: "Today {today} credits · 7-day {sevenDay}",
  usageCreditsTotal: "Total used {total} credits",
  usageStoppedBalanceTitle: "Account balance is empty",
  usageStoppedBalanceBody: "This session paused because {agent} ran out of balance. Add funds and send a message to continue.",
  usageRateLimitTitleReset: "Too many requests, try after {time}",
  usageRateLimitTitleUnknown: "Too many requests right now",
  usageRateLimitBody: "{agent} hit a rate limit, not a session error. Wait a moment and send another message to continue.",
  usageNetworkStopTitle: "Network connection interrupted",
  usageNetworkStopBody: "Your computer lost its connection to {agent}. Check the computer's network and send a message to retry.",
  usageUserStopTitle: "This turn was stopped",
  usageUserStopBody: "You stopped this turn. Send a follow-up message below whenever you're ready to continue.",
};
