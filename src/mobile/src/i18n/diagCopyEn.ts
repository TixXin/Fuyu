import type { diagCopyZh } from "./diagCopyZh.ts";

export const diagCopyEn: Record<keyof typeof diagCopyZh, string> = {
  diagCopyButton: "Copy diagnostic info",
  diagCopied: "Diagnostic info copied",
  diagCopyHint: "Network addresses, keys, computer names, and usernames are removed automatically before copying.",
  diagCopyDemoHint: "Demo mode is on. This copies sample data only, with none of your real device info.",
  diagCopyFailed: "Couldn't copy diagnostic info. Please try again.",
};
