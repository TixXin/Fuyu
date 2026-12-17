import type { pushCategoriesZh } from "./pushCategoriesZh.ts";

export const pushCategoriesEn: Record<keyof typeof pushCategoriesZh, string> = {
  pushKindApprovalHint: "When an action needs approval or a question waits for you (still alerts even if a session is muted)",
  pushKindAttention: "Waiting for your reply",
  pushKindAttentionHint: "When a turn pauses and waits for your next message",
  pushKindDoneTitle: "Task finished",
  pushKindDoneHint: "When the assistant finishes a turn",
  pushKindErrorTitle: "Error or quota reached",
  pushKindErrorHint: "When a run stops with an error or runs out of quota",
  pushMutedSessionsCount: "{count} muted sessions",
  pushMutedSessionsOne: "1 muted session",
  pushMutedApprovalNote: "Muting silences reply, finished, and error alerts; approvals still notify you.",
  pushClearMuted: "Unmute all",
  pushClearMutedA11y: "{computer}, unmute all muted sessions",
  sessionMute: "Mute this session",
  sessionUnmute: "Unmute this session",
  sessionMutedToast: "Session muted (approvals will still alert you)",
  sessionUnmutedToast: "Lock screen alerts restored for this session",
};
