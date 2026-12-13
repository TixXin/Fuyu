import type { sessionPolishZh } from "./sessionPolishZh.ts";

export const sessionPolishEn: Record<keyof typeof sessionPolishZh, string> = {
  composerStopSent: "Stop requested. Waiting for the agent to stop…",
  composerStopOldDesktop: "Fuyu on your computer is too old. Update it to stop a session from your phone.",
  composerStopOffline: "Stop (computer offline)",
  composerStopCooling: "Stop (wait a moment)",
  sessionLoadingTitle: "Loading messages…",
  sessionLoadingBody: "Fetching this session's transcript from your computer.",
  sessionErrorTitle: "Couldn't load messages",
  sessionErrorBody: "The computer couldn't return this transcript right now. Make sure Fuyu is running, then tap Retry.",
  sessionTimeoutBody: "The computer took too long to respond. Make sure it's awake and online, then tap Retry.",
  sessionOfflineBody: "Not connected to the computer, so messages can't load yet. Check your connection and reconnect.",
  sessionConnectingBody: "Reconnecting to your computer. Messages will load automatically once online.",
  sessionOutdatedTitle: "Update Fuyu on your computer",
  sessionOutdatedBody: "Fuyu or the Phone remote plugin on your computer is too old to load this session's transcript. Update it on the computer first.",
  sessionNoPermissionTitle: "Can't view this session yet",
  sessionNoPermissionBody: "Access to this session isn't enabled on your computer. Check Settings › Plugins › Phone remote in Fuyu, then retry.",
  sessionEmptyTitle: "No messages yet",
  sessionEmptyBody: "Send a message below or start talking on your computer and the transcript will appear here.",
  sessionEarlierOldDesktop: "Showing the latest 200 messages. Update Fuyu on your computer to view earlier ones.",
};
