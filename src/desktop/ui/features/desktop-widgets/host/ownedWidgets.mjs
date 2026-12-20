import { VALID_WIDGET_ID, readSlotIdsFromFile } from "./slotAst.mjs";

export { VALID_WIDGET_ID };

export function resolveOwnedWidgetIds(entry, sourceSymbol, runtimeOwnedMap = null) {
  const pluginId = typeof entry?.options?.id === "string" && entry.options.id ? entry.options.id : null;
  const meta = entry?.options?.[sourceSymbol] ?? null;
  const declared = meta?.declared ?? entry?.options ?? {};
  const desktopMeta = meta?.desktopWidgets ?? declared.desktopWidgets ?? entry?.options?.desktopWidgets ?? null;

  const explicit = desktopMeta?.widgets ?? desktopMeta?.widgetIds ?? entry?.options?.widgetIds;
  if (Array.isArray(explicit)) {
    const declaredIds = new Set();
    for (const item of explicit) {
      const id = typeof item === "string" ? item.trim() : typeof item?.id === "string" ? item.id.trim() : "";
      if (id && VALID_WIDGET_ID.test(id)) declaredIds.add(id);
    }
    return declaredIds;
  }

  const ids = new Set();
  const runtimeIds = pluginId && runtimeOwnedMap ? runtimeOwnedMap.get(pluginId) : null;
  if (runtimeIds) {
    for (const id of runtimeIds) {
      if (typeof id === "string" && VALID_WIDGET_ID.test(id)) ids.add(id);
    }
  }

  const clients = Array.isArray(meta?.clients) ? meta.clients : [];
  let hasWidgetClient = false;
  for (const client of clients) {
    if ((client?.window === "desktop" || client?.window === "island") && typeof client.file === "string") {
      hasWidgetClient = true;
      for (const id of readSlotIdsFromFile(client.file)) ids.add(id);
    }
  }

  if (ids.size > 0 || hasWidgetClient || Boolean(runtimeIds)) return ids;
  return null;
}

export function buildOwnedWidgetsMap(entries, sourceSymbol, runtimeOwnedMap = null) {
  const map = new Map();
  for (const entry of entries) {
    const pluginId = typeof entry?.options?.id === "string" && entry.options.id ? entry.options.id : null;
    if (!pluginId) continue;
    const ids = resolveOwnedWidgetIds(entry, sourceSymbol, runtimeOwnedMap);
    if (ids && ids.size > 0) map.set(pluginId, ids);
  }
  if (runtimeOwnedMap) {
    for (const [pluginId, runtimeSet] of runtimeOwnedMap.entries()) {
      if (!runtimeSet || runtimeSet.size === 0) continue;
      const merged = new Set(map.get(pluginId) ?? []);
      for (const id of runtimeSet) {
        if (typeof id === "string" && VALID_WIDGET_ID.test(id)) merged.add(id);
      }
      if (merged.size > 0) map.set(pluginId, merged);
    }
  }
  return map;
}

const PEER_WINDOW = "peer";
const LAYOUT_PERMISSION = "desktop:layout";
const SYSTEM_READ_PERMISSION = "system:read";

export function buildEntryInfo(
  entry,
  { sourceSymbol, tierSymbol, builtinOwner, callerWindow = null, locale = "zh-CN", runtimeOwnedMap = null },
) {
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
      ? locale === "en"
        ? displayName.en ?? displayName["zh-CN"] ?? null
        : displayName["zh-CN"] ?? displayName.en ?? null
      : typeof displayName === "string"
        ? displayName
        : null;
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
    ownedWidgetIds: resolveOwnedWidgetIds(entry, sourceSymbol, runtimeOwnedMap),
    defaultSize: typeof desktopMeta?.defaultSize === "string" ? desktopMeta.defaultSize : undefined,
    active: entry?.options?.disabled !== true,
  };
}
