import { readFileSync, statSync } from "node:fs";

const SLOT_ADD_RE = /slots\.add\(\s*["'](?:desktop|island)\.widget\/v1["']\s*,\s*\{([\s\S]{0,800}?)\}/g;
const ID_PROP_RE = /(?<![A-Za-z0-9_$])id\s*:\s*["']([A-Za-z0-9][A-Za-z0-9._:-]{0,63})["']/;

const fileCache = new Map();

function extractSlotIdsFromSource(source) {
  const ids = new Set();
  for (const match of source.matchAll(SLOT_ADD_RE)) {
    const idMatch = ID_PROP_RE.exec(match[1]);
    if (idMatch) ids.add(idMatch[1]);
  }
  return ids;
}

function readSlotIdsFromFile(filePath) {
  try {
    const stat = statSync(filePath);
    const cached = fileCache.get(filePath);
    if (cached && cached.mtimeMs === stat.mtimeMs && cached.size === stat.size) {
      return cached.ids;
    }
    const text = readFileSync(filePath, "utf8");
    const ids = extractSlotIdsFromSource(text);
    fileCache.set(filePath, { mtimeMs: stat.mtimeMs, size: stat.size, ids });
    return ids;
  } catch {
    return new Set();
  }
}

export function resolveOwnedWidgetIds(entry, sourceSymbol) {
  const meta = entry?.options?.[sourceSymbol] ?? null;
  const declared = meta?.declared ?? entry?.options ?? {};
  const desktopMeta = meta?.desktopWidgets ?? declared.desktopWidgets ?? entry?.options?.desktopWidgets ?? null;
  const ids = new Set();

  const explicit = desktopMeta?.widgetIds ?? desktopMeta?.widgets ?? entry?.options?.widgetIds;
  if (Array.isArray(explicit)) {
    for (const item of explicit) {
      const id = typeof item === "string" ? item.trim() : typeof item?.id === "string" ? item.id.trim() : "";
      if (id) ids.add(id);
    }
  }

  const clients = Array.isArray(meta?.clients) ? meta.clients : [];
  let scannedFile = false;
  for (const client of clients) {
    if ((client?.window === "desktop" || client?.window === "island") && typeof client.file === "string") {
      scannedFile = true;
      for (const id of readSlotIdsFromFile(client.file)) ids.add(id);
    }
  }

  if (ids.size > 0 || scannedFile) return ids;
  return null;
}

export function buildOwnedWidgetsMap(entries, sourceSymbol) {
  const map = new Map();
  for (const entry of entries) {
    const pluginId = typeof entry?.options?.id === "string" && entry.options.id ? entry.options.id : null;
    if (!pluginId) continue;
    const ids = resolveOwnedWidgetIds(entry, sourceSymbol);
    if (ids && ids.size > 0) map.set(pluginId, ids);
  }
  return map;
}

const PEER_WINDOW = "peer";
const LAYOUT_PERMISSION = "desktop:layout";
const SYSTEM_READ_PERMISSION = "system:read";

export function buildEntryInfo(entry, { sourceSymbol, tierSymbol, builtinOwner, callerWindow = null, locale = "zh-CN" }) {
  const pluginId = typeof entry?.options?.id === "string" && entry.options.id ? entry.options.id : null;
  const meta = entry?.options?.[sourceSymbol] ?? null;
  const declared = meta?.declared ?? entry?.options ?? {};
  const permissions = Array.isArray(declared.permissions)
    ? declared.permissions
    : Array.isArray(meta?.permissions)
      ? meta.permissions
      : Array.isArray(entry?.options?.permissions)
        ? entry.options.permissions
        : [];
  const slots = Array.isArray(declared.slots)
    ? declared.slots
    : Array.isArray(entry?.options?.slots)
      ? entry.options.slots
      : [];
  const desktopMeta = meta?.desktopWidgets ?? declared.desktopWidgets ?? entry?.options?.desktopWidgets ?? null;
  const kind = meta?.kind ?? declared.kind ?? entry?.options?.kind ?? null;
  const client = declared.client ?? entry?.options?.client ?? null;
  const hasDesktopClient = Array.isArray(client)
    ? client.includes("desktop")
    : Array.isArray(meta?.clients)
      ? meta.clients.some((item) => item?.window === "desktop")
      : Boolean(client && typeof client === "object" && client.desktop);
  const isBuiltin = meta?.source === "builtin" || pluginId === builtinOwner;
  const isRestricted = callerWindow === PEER_WINDOW || entry?.options?.[tierSymbol] === "restricted";
  const displayName = meta?.displayName ?? declared.displayName ?? entry?.options?.displayName ?? null;
  const readableName =
    displayName && typeof displayName === "object"
      ? (locale === "en" ? displayName.en || displayName["zh-CN"] : displayName["zh-CN"] || displayName.en) || pluginId
      : typeof displayName === "string"
        ? displayName
        : pluginId;
  const canPlaceDesktopWidgets =
    pluginId === builtinOwner ||
    kind === "desktop-widget" ||
    kind === "hybrid" ||
    Boolean(desktopMeta) ||
    hasDesktopClient ||
    slots.includes("desktop.widget/v1") ||
    slots.includes("island.widget/v1");
  return {
    pluginId,
    readableName,
    isBuiltin,
    isRestricted,
    hasLayoutPermission: !isRestricted && permissions.includes(LAYOUT_PERMISSION),
    hasSystemRead: isBuiltin || permissions.includes(SYSTEM_READ_PERMISSION),
    canPlaceDesktopWidgets,
    ownedWidgetIds: resolveOwnedWidgetIds(entry, sourceSymbol),
    defaultSize: typeof desktopMeta?.defaultSize === "string" ? desktopMeta.defaultSize : undefined,
    active: entry?.options?.disabled !== true,
  };
}
