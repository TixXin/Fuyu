import { pickRelayError, relayErrorNotice, type RelayErrorKey, type RelayErrorTitleKey } from "./selfHost.ts";
import type { WebKeyProblem } from "./webIdentity.ts";

export type OfflineNotice = { titleKey: RelayErrorTitleKey | "webKeyTitle"; bodyKey: RelayErrorKey | `err${WebKeyProblem}` };

export function webKeyNotice(code: string | null | undefined): OfflineNotice | null {
  return code === "WEB_KEY_UNREADABLE" || code === "WEB_KEY_NOT_KEPT" ? { titleKey: "webKeyTitle", bodyKey: `err${code}` } : null;
}

export function offlineNotice(code: string | null | undefined): OfflineNotice | null {
  return webKeyNotice(code) ?? relayErrorNotice(code);
}

export function sharedOfflineNotice(computers: readonly { state: string; error?: string | null }[], revokedCount: number): OfflineNotice | null {
  const broken = computers.find((item) => item.state === "offline" && webKeyNotice(item.error));
  if (broken) return webKeyNotice(broken.error);
  return revokedCount === 0 ? relayErrorNotice(pickRelayError(computers)) : null;
}
