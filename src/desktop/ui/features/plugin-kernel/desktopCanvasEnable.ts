import { readString, writeString } from "../../lib/storage";
import {
  saveDesktopWidgetsCanvasSettings,
  setDesktopWidgetsCanvasEnabled,
} from "./desktop-widgets-grants/api";

const STORAGE_KEY = "fuyu-desktop-widgets";

export interface DesktopCanvasBootstrapSettings {
  enabled: boolean;
  monitorKey: string | null;
  locked: boolean;
  opacity: number;
  widgets: { id: string; size?: string; x?: number; y?: number; monitorKey?: string; hidden?: boolean }[];
}

function defaultBootstrapSettings(): DesktopCanvasBootstrapSettings {
  return {
    enabled: false,
    monitorKey: null,
    locked: false,
    opacity: 84,
    widgets: [
      { id: "todos", size: "m", x: 928, y: 32 },
      { id: "system-status", size: "s", x: 928, y: 224 },
    ],
  };
}

function parseRawSettings(raw: string | null | undefined): DesktopCanvasBootstrapSettings {
  if (typeof raw !== "string" || raw.trim() === "") return defaultBootstrapSettings();
  try {
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      return defaultBootstrapSettings();
    }
    const widgets = Array.isArray(parsed.widgets)
      ? parsed.widgets.filter(
          (w): w is DesktopCanvasBootstrapSettings["widgets"][number] =>
            Boolean(w && typeof w === "object" && !Array.isArray(w) && typeof (w as { id?: unknown }).id === "string"),
        )
      : defaultBootstrapSettings().widgets;
    return {
      ...(parsed as unknown as DesktopCanvasBootstrapSettings),
      enabled: parsed.enabled === true,
      monitorKey: typeof parsed.monitorKey === "string" && parsed.monitorKey.trim() ? parsed.monitorKey.trim() : null,
      locked: parsed.locked === true,
      opacity: typeof parsed.opacity === "number" && Number.isFinite(parsed.opacity) ? parsed.opacity : 84,
      widgets,
    };
  } catch {
    return defaultBootstrapSettings();
  }
}

export function saveDesktopCanvasSettingsLocal(
  updater: (current: DesktopCanvasBootstrapSettings) => DesktopCanvasBootstrapSettings,
): DesktopCanvasBootstrapSettings {
  const raw = readString(STORAGE_KEY);
  const current = parseRawSettings(raw);
  const next = updater(current);
  const encoded = JSON.stringify(next);
  writeString(STORAGE_KEY, encoded);
  void saveDesktopWidgetsCanvasSettings(encoded, raw).catch(() => undefined);
  return next;
}

export function setNativeDesktopCanvasEnabled(
  enabled: boolean,
  monitorKey: string | null,
  monitorKeys: string[],
): Promise<unknown> {
  return setDesktopWidgetsCanvasEnabled(enabled, monitorKey, monitorKeys);
}
