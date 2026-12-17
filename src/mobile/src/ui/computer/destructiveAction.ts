import type { TextKey } from "../../i18n/zh.ts";

export function needsConfirm(action: { destructive?: unknown; dispatch: { kind: string } }): boolean {
  return action.destructive === true && action.dispatch.kind !== "openUrl";
}

type Translate = (key: TextKey, params?: Record<string, string | number>) => string;

export function destructiveConfirm(t: Translate, label: string): { title: string; body: string; ok: string; cancel: string } {
  return {
    title: t("pcDestructiveTitle", { name: label }),
    body: t("pcDestructiveBody"),
    ok: t("pcDestructiveOk"),
    cancel: t("cancel"),
  };
}
