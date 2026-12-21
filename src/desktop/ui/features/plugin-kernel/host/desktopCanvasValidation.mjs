import { DESKTOP_CANVAS_MEDIA_MODES } from "@fuyu/plugin-services";
import { SOURCE, TIER } from "./callerLayer.mjs";

const BUILTIN_DESKTOP_WIDGETS_OWNER = "desktop-widgets";
const FOUNDATION_DESKTOP_WIDGETS_OWNER = "@fuyu/base-desktop-widgets";
const VALID_WIDGET_ID = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$/;
const VALID_MEDIA_GRANT_ID = /^[0-9a-f]{16}$/;

export const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function canvasError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

export function declaredPermissionsOfEntry(entry, sourceSymbol = SOURCE) {
  const meta = entry?.options?.[sourceSymbol] ?? null;
  const raw = meta?.declared?.permissions ?? meta?.permissions ?? entry?.options?.permissions;
  return Array.isArray(raw) ? raw.filter((item) => typeof item === "string") : [];
}

function sanitizeDisplayName(raw) {
  if (typeof raw === "string" && raw.trim() !== "") return raw.trim();
  if (!isObject(raw)) return null;
  const out = {};
  for (const [locale, text] of Object.entries(raw)) {
    if (typeof text === "string" && text.trim() !== "") out[locale] = text.trim();
  }
  return Object.keys(out).length > 0 ? out : null;
}

export function resolveReadableName(displayName, locale = "zh-CN") {
  if (typeof displayName === "string") return displayName;
  if (!isObject(displayName)) return null;
  if (locale === "en") return displayName.en ?? displayName["zh-CN"] ?? null;
  return displayName["zh-CN"] ?? displayName.en ?? null;
}

export function buildCanvasContributorRecord(
  entry,
  { sourceSymbol = SOURCE, tierSymbol = TIER } = {},
) {
  const id = typeof entry?.options?.id === "string" && entry.options.id ? entry.options.id : null;
  if (!id) return null;
  const meta = entry?.options?.[sourceSymbol] ?? null;
  const declared = meta?.declared ?? entry?.options ?? {};
  const permissions = declaredPermissionsOfEntry(entry, sourceSymbol);
  const slots = Array.isArray(declared.slots)
    ? declared.slots
    : Array.isArray(entry?.options?.slots)
      ? entry.options.slots
      : [];
  const desktopMeta = meta?.desktopWidgets ?? declared.desktopWidgets ?? entry?.options?.desktopWidgets ?? null;
  const kind = meta?.kind ?? declared.kind ?? entry?.options?.kind ?? null;
  const client = declared.client ?? entry?.options?.client ?? null;
  const clients = Array.isArray(meta?.clients) ? meta.clients : [];
  const hasDesktopClient = Array.isArray(client)
    ? client.includes("desktop")
    : clients.length > 0
      ? clients.some((item) => item?.window === "desktop")
      : Boolean(isObject(client) && client.desktop);
  const hasWidgetClient =
    hasDesktopClient ||
    clients.some((item) => item?.window === "island") ||
    (Array.isArray(client) ? client.includes("island") : Boolean(isObject(client) && client.island));
  const explicit = desktopMeta?.widgets ?? desktopMeta?.widgetIds ?? entry?.options?.widgetIds;
  const ids = [];
  const seen = new Set();
  if (Array.isArray(explicit)) {
    for (const item of explicit) {
      const wid = typeof item === "string" ? item.trim() : typeof item?.id === "string" ? item.id.trim() : "";
      if (wid && VALID_WIDGET_ID.test(wid) && !seen.has(wid)) {
        seen.add(wid);
        ids.push(wid);
      }
    }
  }
  const ownedWidgetIds = Array.isArray(explicit) || ids.length > 0 || hasWidgetClient ? ids : null;
  const restricted = entry?.options?.[tierSymbol] === "restricted";
  const canPlaceDesktopWidgets =
    id === BUILTIN_DESKTOP_WIDGETS_OWNER ||
    id === FOUNDATION_DESKTOP_WIDGETS_OWNER ||
    kind === "desktop-widget" ||
    kind === "hybrid" ||
    Boolean(desktopMeta) ||
    hasDesktopClient ||
    slots.includes("desktop.widget/v1") ||
    slots.includes("island.widget/v1");
  const defaultSize = typeof desktopMeta?.defaultSize === "string" ? desktopMeta.defaultSize : undefined;
  return {
    id,
    active: entry?.options?.disabled !== true,
    restricted,
    hasLayoutPermission: !restricted && permissions.includes("desktop:layout"),
    hasSystemRead: !restricted && permissions.includes("system:read"),
    canPlaceDesktopWidgets,
    ownedWidgetIds,
    ...(defaultSize !== undefined ? { defaultSize } : {}),
    displayName: sanitizeDisplayName(meta?.displayName ?? declared.displayName ?? entry?.options?.displayName ?? null),
  };
}

export function normalizePickMediaParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => key === "mode")) {
    throw canvasError("bad-params", 'desktop.canvas/v1 pickMedia takes { mode: "file" | "folder" }');
  }
  if (!DESKTOP_CANVAS_MEDIA_MODES.includes(params.mode)) {
    throw canvasError("bad-params", 'desktop.canvas/v1 pickMedia mode must be "file" or "folder"');
  }
  return { mode: params.mode };
}

export function normalizeMediaGrantParams(params, method) {
  if (!isObject(params) || !Object.keys(params).every((key) => key === "grantId")) {
    throw canvasError("bad-params", `desktop.canvas/v1 ${method} takes { grantId }`);
  }
  if (typeof params.grantId !== "string" || !VALID_MEDIA_GRANT_ID.test(params.grantId)) {
    throw canvasError("bad-params", `desktop.canvas/v1 ${method} grantId must be a 16-character lowercase hex id`);
  }
  return { grantId: params.grantId };
}

export function normalizeEnsureAddGrantParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => key === "pluginId" || key === "prompt")) {
    throw canvasError("bad-params", "desktop.canvas/v1 ensureAddGrant takes { pluginId, prompt? }");
  }
  if (typeof params.pluginId !== "string" || params.pluginId.trim() === "") {
    throw canvasError("bad-params", "desktop.canvas/v1 ensureAddGrant requires a non-empty pluginId");
  }
  if (params.prompt !== undefined && typeof params.prompt !== "boolean") {
    throw canvasError("bad-params", "desktop.canvas/v1 ensureAddGrant prompt must be a boolean");
  }
  return {
    pluginId: params.pluginId.trim(),
    prompt: params.prompt === true,
  };
}

export function normalizeSyncOwnedWidgetsParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => key === "ownedWidgets") || !isObject(params.ownedWidgets)) {
    throw canvasError("bad-params", "desktop.canvas/v1 syncOwnedWidgets takes { ownedWidgets: Record<string, string[]> }");
  }
  const normalized = {};
  for (const [pluginId, list] of Object.entries(params.ownedWidgets)) {
    const cleanPluginId = pluginId.trim();
    if (!cleanPluginId || !Array.isArray(list)) {
      throw canvasError("bad-params", "desktop.canvas/v1 syncOwnedWidgets entries must map non-empty plugin ids to widget id lists");
    }
    const cleanIds = [];
    const seen = new Set();
    for (const rawId of list) {
      if (typeof rawId !== "string") {
        throw canvasError("bad-params", "desktop.canvas/v1 syncOwnedWidgets widget ids must be strings");
      }
      const trimmed = rawId.trim();
      if (!VALID_WIDGET_ID.test(trimmed)) {
        throw canvasError("bad-params", `desktop.canvas/v1 syncOwnedWidgets invalid widget id "${rawId}"`);
      }
      if (!seen.has(trimmed)) {
        seen.add(trimmed);
        cleanIds.push(trimmed);
      }
    }
    if (cleanIds.length > 0) normalized[cleanPluginId] = cleanIds;
  }
  return normalized;
}
