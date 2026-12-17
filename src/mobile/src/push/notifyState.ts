import type { PushPrefs } from "./prefs.ts";

export function notificationsActive(prefs: Pick<PushPrefs, "enabled">, permission: string): boolean {
  return prefs.enabled && permission === "granted";
}
