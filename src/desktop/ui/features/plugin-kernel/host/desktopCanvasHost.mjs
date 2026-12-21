import { DESKTOP_CANVAS_MEDIA_MODES, desktopCanvasV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const BUILTIN_DESKTOP_WIDGETS_OWNER = "desktop-widgets";
const FOUNDATION_DESKTOP_WIDGETS_OWNER = "@fuyu/base-desktop-widgets";
const GRANT_DECISION_EVENT = "desktopWidgets.grantDecision";
const VALID_WIDGET_ID = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$/;
const VALID_MEDIA_GRANT_ID = /^[0-9a-f]{16}$/;
const PASSED = new Set([
  "permission-denied",
  "permission-undeclared",
  "pending",
  "pending-confirmation",
  "rate-limited",
  "forbidden",
  "bad-params",
  "not-ready",
  "not-found",
  "not-foreground",
  "too-large",
  "timeout",
]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function canvasError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

function fromRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  return canvasError(PASSED.has(reason) ? reason : "failed", String(error?.message ?? error), { reason });
}

function declaredPermissionsOfEntry(entry, sourceSymbol = SOURCE) {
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

function resolveReadableName(displayName, locale = "zh-CN") {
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

function lookupCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item?.options?.id === pluginId) : null;
  return {
    pluginId,
    isRestricted: caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted",
    permissions: declaredPermissionsOfEntry(entry, SOURCE),
  };
}

function requireCanvasCaller(ctx, caller, method, acceptedPermissions) {
  const info = lookupCaller(ctx, caller);
  if (info.isRestricted) {
    throw canvasError("forbidden", "a plugin installed by hand cannot use desktop.canvas/v1; install it from the market or trust it on the plugins page");
  }
  if (caller?.window || !info.pluginId) {
    throw canvasError("forbidden", `desktop.canvas/v1 ${method} is only available to a plugin's host part; its window asks its own host part instead`);
  }
  if (!acceptedPermissions.some((perm) => info.permissions.includes(perm))) {
    const primary = acceptedPermissions[0];
    const label = acceptedPermissions.map((perm) => `"${perm}"`).join(" or ");
    throw canvasError("permission-undeclared", `desktop.canvas/v1 ${method} requires ${label} in fuyu.permissions`, {
      permission: primary,
    });
  }
  return info;
}

function listCanvasContributors(ctx) {
  if (!ctx?.loader || typeof ctx.loader.entries !== "function") return [];
  const out = [];
  for (const entry of ctx.loader.entries()) {
    const record = buildCanvasContributorRecord(entry, { sourceSymbol: SOURCE, tierSymbol: TIER });
    if (record) out.push(record);
  }
  return out;
}

export function provideDesktopCanvasService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`desktopWidgets.${method}`, params).catch((error) => {
      throw fromRust(error);
    });

  const provider = ctx.services.provide(desktopCanvasV1, {
    displays: async (_params, caller) => {
      requireCanvasCaller(ctx, caller, "displays", ["desktop:bounds", "desktop:layout"]);
      const st = await call("state", null);
      return { displays: Array.isArray(st?.displays) ? st.displays : [] };
    },

    state: async (_params, caller) => {
      requireCanvasCaller(ctx, caller, "state", ["desktop:layout"]);
      const st = await call("state", null);
      return {
        supported: st?.supported !== false,
        open: st?.open === true,
        visible: st?.visible === true,
        bootstrapping: st?.bootstrapping === true,
        builtinEnabled: st?.builtinEnabled !== false,
        displays: Array.isArray(st?.displays) ? st.displays : [],
        plugins: listCanvasContributors(ctx),
      };
    },

    syncOwnedWidgets: async (params, caller) => {
      requireCanvasCaller(ctx, caller, "syncOwnedWidgets", ["desktop:layout"]);
      const ownedWidgets = normalizeSyncOwnedWidgetsParams(params);
      const res = await call("syncOwnedWidgets", { ownedWidgets });
      return { synced: Boolean(res) };
    },

    grantStatus: async (params, caller) => {
      if (params !== undefined && params !== null && (!isObject(params) || !Object.keys(params).every((k) => k === "pluginId"))) {
        throw canvasError("bad-params", "desktop.canvas/v1 grantStatus takes { pluginId? }");
      }
      const requestedId =
        isObject(params) && params.pluginId !== undefined
          ? typeof params.pluginId === "string" && params.pluginId.trim() !== ""
            ? params.pluginId.trim()
            : (() => {
                throw canvasError("bad-params", "desktop.canvas/v1 grantStatus pluginId must be a non-empty string");
              })()
          : null;
      const callerInfo = lookupCaller(ctx, caller);
      const queryingOther = requestedId !== null && requestedId !== callerInfo.pluginId;
      const info = requireCanvasCaller(
        ctx,
        caller,
        "grantStatus",
        queryingOther ? ["desktop:layout"] : ["desktop:bounds", "desktop:layout"],
      );
      return call("grantStatus", { pluginId: requestedId ?? info.pluginId });
    },

    ensureAddGrant: async (params, caller) => {
      requireCanvasCaller(ctx, caller, "ensureAddGrant", ["desktop:layout"]);
      const normalized = normalizeEnsureAddGrantParams(params);
      const targetEntry = ctx.loader
        ? [...ctx.loader.entries()].find((item) => item?.options?.id === normalized.pluginId) ?? null
        : null;
      const targetRecord = targetEntry
        ? buildCanvasContributorRecord(targetEntry, { sourceSymbol: SOURCE, tierSymbol: TIER })
        : null;
      const locale = typeof ctx?.locale?.current === "function" ? ctx.locale.current() : "zh-CN";
      const pluginName = resolveReadableName(targetRecord?.displayName ?? null, locale);
      const allowPrompt = normalized.prompt && targetRecord?.restricted !== true;
      return call("ensureAddGrant", {
        pluginId: normalized.pluginId,
        pluginName,
        prompt: allowPrompt,
      });
    },

    pickMedia: async (params, caller) => {
      const info = requireCanvasCaller(ctx, caller, "pickMedia", ["desktop:media"]);
      const normalized = normalizePickMediaParams(params);
      const picked = await call("pickMedia", { pluginId: info.pluginId, mode: normalized.mode });
      if (!picked) return null;
      return {
        grantId: picked.grantId,
        mode: picked.mode,
        label: picked.label,
        count: picked.count,
        paths: Array.isArray(picked.paths) ? picked.paths : [],
      };
    },

    listMedia: async (params, caller) => {
      requireCanvasCaller(ctx, caller, "listMedia", ["desktop:media"]);
      const normalized = normalizeMediaGrantParams(params, "listMedia");
      const info = await call("listMedia", { grantId: normalized.grantId });
      return {
        grantId: info.grantId,
        mode: info.mode,
        label: info.label,
        count: info.count,
        paths: Array.isArray(info.paths) ? info.paths : [],
      };
    },

    removeMedia: async (params, caller) => {
      requireCanvasCaller(ctx, caller, "removeMedia", ["desktop:media"]);
      const normalized = normalizeMediaGrantParams(params, "removeMedia");
      const res = await call("removeMedia", { grantId: normalized.grantId });
      return { removed: res === true || res?.removed === true };
    },
  });

  ctx.rust.on(GRANT_DECISION_EVENT, (payload) => {
    const pluginId = typeof payload?.pluginId === "string" ? payload.pluginId.trim() : "";
    if (!pluginId) return;
    provider.emit("grantDecision", {
      pluginId,
      requestId: typeof payload?.requestId === "number" ? payload.requestId : null,
      granted: payload?.granted === true,
      reason: typeof payload?.reason === "string" ? payload.reason : null,
    });
  });

  return provider;
}
