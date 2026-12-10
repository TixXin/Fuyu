export const INTEGRATION_HEALTH_DISMISSED_KEY = "fuyu-integration-health-dismissed";

export function loadDismissedIntegrationNotices(storage: Pick<Storage, "getItem"> | null = typeof window !== "undefined" ? window.localStorage : null): Record<string, string> {
  if (!storage) return {};
  try {
    const raw = storage.getItem(INTEGRATION_HEALTH_DISMISSED_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const result: Record<string, string> = {};
    for (const [key, value] of Object.entries(parsed)) {
      if (typeof value === "string") result[key] = value;
    }
    return result;
  } catch {
    return {};
  }
}

export function saveDismissedIntegrationNotices(
  dismissed: Readonly<Record<string, string>>,
  storage: Pick<Storage, "setItem" | "removeItem"> | null = typeof window !== "undefined" ? window.localStorage : null,
) {
  if (!storage) return;
  try {
    const keys = Object.keys(dismissed);
    if (keys.length === 0) storage.removeItem(INTEGRATION_HEALTH_DISMISSED_KEY);
    else storage.setItem(INTEGRATION_HEALTH_DISMISSED_KEY, JSON.stringify(dismissed));
  } catch {
    return;
  }
}
