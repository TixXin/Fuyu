export const VALID_WIDGET_ID = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$/;

const PEER_WINDOW = "peer";
const LAYOUT_PERMISSION = "desktop:layout";
const SYSTEM_READ_PERMISSION = "system:read";

const isContributorRecord = (item) =>
  typeof item === "object" && item !== null && !("options" in item) && typeof item.id === "string";

export function resolveOwnedWidgetIds(entry, sourceSymbol, runtimeOwnedMap = null) {
  if (isContributorRecord(entry)) {
    const pluginId = entry.id || null;
    const staticIds = entry.ownedWidgetIds;
    const runtimeIds = pluginId && runtimeOwnedMap ? runtimeOwnedMap.get(pluginId) : null;
    if (!Array.isArray(staticIds) && !runtimeIds) return null;
    const ids = new Set();
    if (Array.isArray(staticIds)) {
      for (const id of staticIds) {
        if (typeof id === "string" && VALID_WIDGET_ID.test(id)) ids.add(id);
      }
    }
    if (runtimeIds) {
      for (const id of runtimeIds) {
        if (typeof id === "string" && VALID_WIDGET_ID.test(id)) ids.add(id);
      }
    }
    return ids;
  }

  const pluginId = typeof entry?.options?.id === "string" && entry.options.id ? entry.options.id : null;
  const meta = sourceSymbol ? entry?.options?.[sourceSymbol] ?? null : null;
  const declared = meta?.declared ?? entry?.options ?? {};
  const desktopMeta = meta?.desktopWidgets ?? declared.desktopWidgets ?? entry?.options?.desktopWidgets ?? null;

  const explicit = desktopMeta?.widgets ?? desktopMeta?.widgetIds ?? entry?.options?.widgetIds;
  const ids = new Set();
  if (Array.isArray(explicit)) {
    for (const item of explicit) {
      const id = typeof item === "string" ? item.trim() : typeof item?.id === "string" ? item.id.trim() : "";
      if (id && VALID_WIDGET_ID.test(id)) ids.add(id);
    }
  }

  const runtimeIds = pluginId && runtimeOwnedMap ? runtimeOwnedMap.get(pluginId) : null;
  if (runtimeIds) {
    for (const id of runtimeIds) {
      if (typeof id === "string" && VALID_WIDGET_ID.test(id)) ids.add(id);
    }
  }

  const clients = Array.isArray(meta?.clients) ? meta.clients : [];
  const hasWidgetClient = clients.some((client) => client?.window === "desktop" || client?.window === "island");

  if (Array.isArray(explicit) || ids.size > 0 || hasWidgetClient || Boolean(runtimeIds)) return ids;
  return null;
}

export function buildOwnedWidgetsMap(entries, sourceSymbol, runtimeOwnedMap = null) {
  const map = new Map();
  for (const entry of Array.isArray(entries) ? entries : []) {
    const pluginId = isContributorRecord(entry)
      ? entry.id
      : typeof entry?.options?.id === "string" && entry.options.id
        ? entry.options.id
        : null;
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

function formatReadableName(displayName, locale) {
  if (displayName && typeof displayName === "object") {
    return locale === "en"
      ? displayName.en ?? displayName["zh-CN"] ?? null
      : displayName["zh-CN"] ?? displayName.en ?? null;
  }
  return typeof displayName === "string" ? displayName : null;
}

export function buildEntryInfo(
  entry,
  { sourceSymbol, tierSymbol, builtinOwner, callerWindow = null, locale = "zh-CN", runtimeOwnedMap = null } = {},
) {
  if (isContributorRecord(entry)) {
    const isRestricted = callerWindow === PEER_WINDOW || entry.restricted === true;
    return {
      pluginId: entry.id,
      readableName: formatReadableName(entry.displayName, locale),
      isBuiltin: entry.id === builtinOwner,
      isRestricted,
      hasLayoutPermission: !isRestricted && entry.hasLayoutPermission === true,
      hasSystemRead: !isRestricted && entry.hasSystemRead === true,
      canPlaceDesktopWidgets: entry.canPlaceDesktopWidgets === true || entry.id === builtinOwner,
      ownedWidgetIds: resolveOwnedWidgetIds(entry, sourceSymbol, runtimeOwnedMap),
      defaultSize: typeof entry.defaultSize === "string" ? entry.defaultSize : undefined,
      active: entry.active !== false,
    };
  }

  const pluginId = typeof entry?.options?.id === "string" && entry.options.id ? entry.options.id : null;
  const meta = sourceSymbol ? entry?.options?.[sourceSymbol] ?? null : null;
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
  const isBuiltin = pluginId === builtinOwner;
  const isRestricted = callerWindow === PEER_WINDOW || (tierSymbol ? entry?.options?.[tierSymbol] === "restricted" : false);
  const displayName = meta?.displayName ?? declared.displayName ?? entry?.options?.displayName ?? null;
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
    readableName: formatReadableName(displayName, locale),
    isBuiltin,
    isRestricted,
    hasLayoutPermission: !isRestricted && permissions.includes(LAYOUT_PERMISSION),
    hasSystemRead: !isRestricted && permissions.includes(SYSTEM_READ_PERMISSION),
    canPlaceDesktopWidgets,
    ownedWidgetIds: resolveOwnedWidgetIds(entry, sourceSymbol, runtimeOwnedMap),
    defaultSize: typeof desktopMeta?.defaultSize === "string" ? desktopMeta.defaultSize : undefined,
    active: entry?.options?.disabled !== true,
  };
}
