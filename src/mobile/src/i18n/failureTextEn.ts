import type { failureTextZh } from "./failureTextZh.ts";

export const failureTextEn: Record<keyof typeof failureTextZh, string> = {
  outboxErrGeneric: "Tap Retry. If it keeps failing, check your computer.",
  outboxErrTooLarge: "Too large to send. Try something smaller.",
  composerStopFailedRetry: "Couldn't stop it. Tap Stop again, or check your computer.",
};
