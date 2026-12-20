import type { cacheZh } from "./cacheZh.ts";

export const cacheEn: Record<keyof typeof cacheZh, string> = {
  cacheLastSynced: "Last synced {time}",
  cacheClearTitle: "Clear local cache",
  cacheClearHint: "Remove encrypted sessions and clipboard saved on this phone",
  cacheEmptySize: "Empty",
  cacheClearConfirmTitle: "Clear local cache?",
  cacheClearConfirmBody: "This deletes the cached session list, recent conversations, and clipboard text on this phone. Nothing on your computer is affected, and everything will sync again next time you connect.",
  cacheClearConfirmAction: "Clear",
  cacheClearedHint: "Cleared. Data will sync next time your computer connects",
  cacheClearing: "Clearing…",
};
