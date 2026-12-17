import type { PushPrefs } from "./prefs.ts";

export function notificationsActive(prefs: Pick<PushPrefs, "enabled" | "asked">, permission: string): boolean {
  return prefs.enabled && prefs.asked && permission === "granted";
}
