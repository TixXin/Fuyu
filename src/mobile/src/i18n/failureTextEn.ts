import type { failureTextZh } from "./failureTextZh.ts";

export const failureTextEn: Record<keyof typeof failureTextZh, string> = {
  outboxErrGeneric: "Tap Retry. If it keeps failing, check your computer.",
  outboxErrTooLarge: "Too large to send. Try something smaller.",
  composerStopFailedRetry: "Couldn't stop it. Tap Stop again, or check your computer.",
  composerStopNotRunning: "This session has already stopped.",
  composerStopNoChannel: "This session cannot be stopped from your phone. Stop it on your computer.",
};
