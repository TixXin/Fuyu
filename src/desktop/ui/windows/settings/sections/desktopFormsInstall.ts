import type { BuiltinPlugin } from "../../../features/plugin-kernel/types.ts";

export const BASE_DESKTOP_WIDGETS_ID = "@fuyu/base-desktop-widgets";
const BUILTIN_DESKTOP_WIDGETS_ID = "desktop-widgets";

export interface DesktopWidgetsSettingsLike {
  enabled: boolean;
  monitorKey: string | null;
  widgets: readonly { monitorKey?: string; hidden?: boolean }[];
}

function collectRequestedMonitorKeys(settings: DesktopWidgetsSettingsLike): string[] {
  const keys = new Set<string>();
  if (settings.monitorKey && settings.monitorKey.trim() !== "") {
    keys.add(settings.monitorKey.trim());
  }
  for (const item of settings.widgets) {
    if (item.hidden === true) continue;
    if (typeof item.monitorKey === "string" && item.monitorKey.trim() !== "") {
      keys.add(item.monitorKey.trim());
    }
  }
  return [...keys];
}

export function shouldShowDesktopWidgetsInstallRow(input: {
  formRowCount: number;
  builtins: readonly BuiltinPlugin[] | null;
  builtinsSettled: boolean;
  installedPluginIds: ReadonlySet<string> | null;
  dormantPluginIds: ReadonlySet<string>;
}): boolean {
  if (input.formRowCount > 0) return false;
  if (input.dormantPluginIds.has(BASE_DESKTOP_WIDGETS_ID)) return false;
  if (!input.builtinsSettled) return false;
  const builtin = input.builtins?.find((item) => item.id === BUILTIN_DESKTOP_WIDGETS_ID) ?? null;
  const hasBuiltinFallback =
    builtin !== null && builtin.retired !== true && !builtin.supersededBy;
  if (hasBuiltinFallback) return false;
  if (input.installedPluginIds?.has(BASE_DESKTOP_WIDGETS_ID)) return false;
  return true;
}

function isNoIndexError(error: unknown): boolean {
  if (!error || typeof error !== "object") return false;
  const code = (error as { code?: unknown }).code;
  const message = String((error as { message?: unknown }).message ?? "");
  return code === "no-index" || /market index is not available/i.test(message);
}

export async function installAndEnableBaseDesktopWidgets<T extends DesktopWidgetsSettingsLike>(deps: {
  installMarket: (params: { name: string }) => Promise<unknown>;
  refreshMarket: () => Promise<unknown>;
  saveDesktopWidgets: (updater: (current: T) => T) => T;
  enableNativeDesktopWidgets: (
    open: boolean,
    monitorKey: string | null,
    monitorKeys: string[],
  ) => Promise<unknown>;
}): Promise<T> {
  try {
    await deps.installMarket({ name: BASE_DESKTOP_WIDGETS_ID });
  } catch (error) {
    if (!isNoIndexError(error)) throw error;
    await deps.refreshMarket();
    await deps.installMarket({ name: BASE_DESKTOP_WIDGETS_ID });
  }
  const next = deps.saveDesktopWidgets((current) => ({ ...current, enabled: true }));
  const visibleCount = next.widgets.filter((item) => item.hidden !== true).length;
  await deps
    .enableNativeDesktopWidgets(
      next.enabled && visibleCount > 0,
      next.monitorKey,
      collectRequestedMonitorKeys(next),
    )
    .catch(() => undefined);
  return next;
}
