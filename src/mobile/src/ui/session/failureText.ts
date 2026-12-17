import type { TextKey } from "../../i18n/zh.ts";
import { attachmentErrorKey } from "../../core/sessionAttachments.ts";
import { replyErrorKey } from "./desktopReply.ts";

type ProblemEntry = { problemCode?: string; attachments?: readonly unknown[] };

export function outboxProblemKey(entry: ProblemEntry): TextKey {
  const code = entry.problemCode;
  if (!code) return "outboxErrGeneric";
  const reply = replyErrorKey(code);
  if (reply) return reply;
  if (code === "TOO_LARGE") return "outboxErrTooLarge";
  if (entry.attachments?.length) {
    const attached = attachmentErrorKey(code);
    if (attached !== "attachErrFailed") return attached;
  }
  return "outboxErrGeneric";
}

export function stopFailureKey(answer: { stopped?: boolean; errorCode?: string } | null | undefined): TextKey | null {
  if (answer?.stopped) return null;
  return replyErrorKey(answer?.errorCode) ?? "composerStopFailedRetry";
}
