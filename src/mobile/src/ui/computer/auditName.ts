import type { AuditEntry } from "../../core/surfaces.ts";
import type { TextKey } from "../../i18n/zh.ts";

const PLUGINS: Record<string, TextKey> = {
  "builtin:clipboard": "clipTitle",
  "builtin:media": "pcMedia",
  "builtin:system": "pcSystem",
  "builtin:timers": "pcTimers",
  "builtin:file-shelf": "pcShelf",
  "builtin:actions": "pcActions",
};

export function auditName(entry: AuditEntry, t: (key: TextKey) => string): string {
  const owner = PLUGINS[entry.plugin];
  return `${owner ? t(owner) : entry.plugin} · ${entry.method}`;
}
