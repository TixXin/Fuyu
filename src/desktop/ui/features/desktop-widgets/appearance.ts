import { matchStylePreset } from "./stylePresets.ts";
import type {
  DesktopWidgetAppearance,
  DesktopWidgetImageBackground,
  DesktopWidgetImageFit,
  DesktopWidgetImageOrder,
  DesktopWidgetMaterial,
  DesktopWidgetsSettings,
} from "./types.ts";

export const MIN_DESKTOP_OPACITY = 0;
export const MAX_DESKTOP_OPACITY = 100;
export const DEFAULT_DESKTOP_OPACITY = 84;

const VALID_MATERIALS = new Set<DesktopWidgetMaterial>(["solid", "liquid-glass", "image", "frameless"]);
const VALID_FITS = new Set<DesktopWidgetImageFit>(["cover", "contain", "fill"]);
const VALID_ORDERS = new Set<DesktopWidgetImageOrder>(["sequential", "shuffle"]);

export function clampDesktopOpacity(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_DESKTOP_OPACITY;
  return Math.max(MIN_DESKTOP_OPACITY, Math.min(MAX_DESKTOP_OPACITY, Math.round(value)));
}

export function normalizeImageBackground(raw: unknown): DesktopWidgetImageBackground | null {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return null;
  const rec = raw as Record<string, unknown>;
  const grantId = typeof rec.grantId === "string" && /^[0-9a-f]{16}$/.test(rec.grantId) ? rec.grantId : "";
  if (!grantId) return null;
  const mode = rec.mode === "folder" ? "folder" : "file";
  const label = typeof rec.label === "string" ? rec.label.trim() : "";
  const fit = typeof rec.fit === "string" && VALID_FITS.has(rec.fit as DesktopWidgetImageFit)
    ? (rec.fit as DesktopWidgetImageFit)
    : "cover";
  const order = typeof rec.order === "string" && VALID_ORDERS.has(rec.order as DesktopWidgetImageOrder)
    ? (rec.order as DesktopWidgetImageOrder)
    : "sequential";
  const intervalRaw = typeof rec.intervalSec === "number" && Number.isFinite(rec.intervalSec) ? Math.round(rec.intervalSec) : 300;
  const intervalSec = Math.max(10, Math.min(86_400, intervalRaw));
  const scrimRaw = typeof rec.scrim === "number" && Number.isFinite(rec.scrim) ? Math.round(rec.scrim) : 28;
  const scrim = Math.max(0, Math.min(80, scrimRaw));
  const blurRaw = typeof rec.blur === "number" && Number.isFinite(rec.blur) ? Math.round(rec.blur) : 0;
  const blur = Math.max(0, Math.min(24, blurRaw));
  return { grantId, mode, label, fit, intervalSec, order, scrim, blur };
}

export function normalizeAppearance(raw: unknown): DesktopWidgetAppearance | undefined {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return undefined;
  const rec = raw as Record<string, unknown>;
  const out: DesktopWidgetAppearance = {};
  if (typeof rec.material === "string" && VALID_MATERIALS.has(rec.material as DesktopWidgetMaterial)) {
    out.material = rec.material as DesktopWidgetMaterial;
  }
  const preset = matchStylePreset(rec.preset, out.material);
  if (preset) out.preset = preset;
  if (typeof rec.opacity === "number" && Number.isFinite(rec.opacity)) {
    out.opacity = clampDesktopOpacity(rec.opacity);
  }
  if (typeof rec.blur === "number" && Number.isFinite(rec.blur)) {
    out.blur = Math.max(0, Math.min(48, Math.round(rec.blur)));
  }
  if (rec.image !== undefined) {
    const img = normalizeImageBackground(rec.image);
    if (img) out.image = img;
  }
  return Object.keys(out).length > 0 ? out : undefined;
}

const UTF8_ENCODER = new TextEncoder();

export function utf8ByteLength(value: string): number {
  return UTF8_ENCODER.encode(value).length;
}

export function measureWidgetConfigBytes(config: Record<string, unknown>): number {
  return utf8ByteLength(JSON.stringify(config));
}

export function normalizeWidgetConfig(raw: unknown): Record<string, unknown> | undefined {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return undefined;
  const entries = Object.entries(raw as Record<string, unknown>).filter(([, value]) => value !== undefined);
  return entries.length > 0 ? Object.fromEntries(entries) : undefined;
}

export function updateDesktopWidgetAppearance(
  settings: DesktopWidgetsSettings,
  instanceId: string,
  patch: Partial<DesktopWidgetAppearance>,
): DesktopWidgetsSettings {
  return {
    ...settings,
    widgets: settings.widgets.map((item) => {
      if (item.id !== instanceId) return item;
      const merged = normalizeAppearance({ ...(item.appearance ?? {}), ...patch });
      if (!merged) {
        const { appearance: _removed, ...rest } = item;
        return rest;
      }
      return { ...item, appearance: merged };
    }),
  };
}

export function updateDesktopWidgetConfig(
  settings: DesktopWidgetsSettings,
  instanceId: string,
  patch: Record<string, unknown>,
): DesktopWidgetsSettings {
  return {
    ...settings,
    widgets: settings.widgets.map((item) => {
      if (item.id !== instanceId) return item;
      const merged = normalizeWidgetConfig({ ...(item.config ?? {}), ...patch });
      if (!merged) {
        const { config: _removed, ...rest } = item;
        return rest;
      }
      return { ...item, config: merged };
    }),
  };
}
