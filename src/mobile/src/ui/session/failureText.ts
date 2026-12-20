import type { LinkKind } from "../../core/client.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { attachmentErrorKey } from "../../core/sessionAttachments.ts";
import { replyErrorKey } from "./desktopReply.ts";

type ProblemEntry = { problemCode?: string; attachments?: readonly unknown[] };

const CONNECTION_CODES: Record<string, TextKey> = {
  NOT_PAIRED: "errNOT_PAIRED",
  REJECTED: "errREJECTED",
  BUSY: "errBUSY",
  NO_LINK: "errNO_LINK",
};

const STOP_CODES: Record<string, TextKey> = {
  NOT_RUNNING: "composerStopNotRunning",
  NO_INTERRUPT_CHANNEL: "composerStopNoChannel",
  DESKTOP_CONTROL_NOT_GRANTED: "replyReasonControlOffBody",
};

export function outboxProblemKey(entry: ProblemEntry, linkKind: LinkKind | null = null): TextKey {
  const code = entry.problemCode;
  if (!code) return "outboxErrGeneric";
  const reply = replyErrorKey(code);
  if (reply) return reply;
  if (code === "TOO_LARGE") {
    return entry.attachments?.length && linkKind === "relay" ? "attachOutboxTooLargeRelay" : "outboxErrTooLarge";
  }
  if (code === "BUSY" && entry.attachments?.length) return "attachErrBusy";
  const connection = CONNECTION_CODES[code];
  if (connection) return connection;
  if (entry.attachments?.length) {
    const attached = attachmentErrorKey(code);
    if (attached !== "attachErrFailed") return attached;
  }
  return "outboxErrGeneric";
}

export function stopFailureKey(answer: { stopped?: boolean; errorCode?: string } | null | undefined): TextKey | null {
  if (answer?.stopped) return null;
  return (answer?.errorCode && STOP_CODES[answer.errorCode]) || "composerStopFailedRetry";
}
