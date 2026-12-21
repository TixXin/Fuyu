import { desktopCanvasV1 } from "@fuyu/plugin-services";
import { SOURCE, TIER, isFoundationLayer } from "./callerLayer.mjs";
import {
  buildCanvasContributorRecord,
  canvasError,
  declaredPermissionsOfEntry,
  isObject,
  normalizeEnsureAddGrantParams,
  normalizeMediaGrantParams,
  normalizePickMediaParams,
  normalizeSyncOwnedWidgetsParams,
  resolveReadableName,
} from "./desktopCanvasValidation.mjs";

export {
  buildCanvasContributorRecord,
  canvasError,
  normalizeEnsureAddGrantParams,
  normalizeMediaGrantParams,
  normalizePickMediaParams,
  normalizeSyncOwnedWidgetsParams,
};

const PEER_WINDOW = "peer";
const GRANT_DECISION_EVENT = "desktopWidgets.grantDecision";
const MEDIA_PICKED_EVENT = "desktopWidgets.mediaPicked";
const MEDIA_PICK_WAIT_MS = 65_000;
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

function fromRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  return canvasError(PASSED.has(reason) ? reason : "failed", String(error?.message ?? error), { reason });
}

function lookupCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item?.options?.id === pluginId) : null;
  const isRestricted = caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted";
  return {
    pluginId,
    entry,
    isRestricted,
    isFoundation: !isRestricted && Boolean(entry) && isFoundationLayer(entry.options),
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

function requireFoundation(info, method) {
  if (!info.isFoundation) {
    throw canvasError("forbidden", `desktop.canvas/v1 ${method} is restricted to foundation desktop canvas plugins`);
  }
}

function requireSystemRead(info, method) {
  if (!info.permissions.includes("system:read")) {
    throw canvasError("permission-undeclared", `desktop.canvas/v1 ${method} requires "system:read" in fuyu.permissions`, {
      permission: "system:read",
    });
  }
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

function formatMediaGrant(grant) {
  if (!grant) return null;
  return {
    grantId: grant.grantId,
    mode: grant.mode,
    label: grant.label,
    count: grant.count,
    paths: Array.isArray(grant.paths) ? grant.paths : [],
  };
}

export function provideDesktopCanvasService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`desktopWidgets.${method}`, params).catch((error) => {
      throw fromRust(error);
    });
  const pendingMediaPicks = new Map();
  const earlyMediaResults = new Map();

  const applyMediaPickedPayload = (payload, resolve, reject) => {
    const status = payload?.status;
    if (status === "ok" && payload?.grant) {
      resolve(formatMediaGrant(payload.grant));
    } else if (status === "cancelled") {
      resolve(null);
    } else if (status === "timeout") {
      reject(canvasError("timeout", String(payload?.error || "desktop.canvas/v1 pickMedia timed out")));
    } else {
      reject(canvasError("failed", String(payload?.error || "desktop.canvas/v1 pickMedia failed")));
    }
  };

  const settleMediaPick = (requestId, handler) => {
    const waiter = pendingMediaPicks.get(requestId);
    if (!waiter) return false;
    pendingMediaPicks.delete(requestId);
    clearTimeout(waiter.timer);
    handler(waiter);
    return true;
  };

  const provider = ctx.services.provide(desktopCanvasV1, {
    displays: async (_params, caller) => {
      const info = requireCanvasCaller(ctx, caller, "displays", ["desktop:bounds", "desktop:layout"]);
      requireSystemRead(info, "displays");
      const st = await call("state", null);
      return { displays: Array.isArray(st?.displays) ? st.displays : [] };
    },

    state: async (_params, caller) => {
      const info = requireCanvasCaller(ctx, caller, "state", ["desktop:layout"]);
      requireSystemRead(info, "state");
      requireFoundation(info, "state");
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
      const info = requireCanvasCaller(ctx, caller, "syncOwnedWidgets", ["desktop:layout"]);
      requireFoundation(info, "syncOwnedWidgets");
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
      if (queryingOther) requireFoundation(info, "grantStatus");
      return call("grantStatus", { pluginId: requestedId ?? info.pluginId });
    },

    ensureAddGrant: async (params, caller) => {
      const info = requireCanvasCaller(ctx, caller, "ensureAddGrant", ["desktop:layout"]);
      const normalized = normalizeEnsureAddGrantParams(params);
      if (normalized.pluginId !== info.pluginId) {
        requireFoundation(info, "ensureAddGrant");
      }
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
      const callerRecord = info.entry
        ? buildCanvasContributorRecord(info.entry, { sourceSymbol: SOURCE, tierSymbol: TIER })
        : null;
      const locale = typeof ctx?.locale?.current === "function" ? ctx.locale.current() : "zh-CN";
      const pluginName = resolveReadableName(callerRecord?.displayName ?? null, locale);
      const started = await call("pickMedia", {
        pluginId: info.pluginId,
        pluginName,
        mode: normalized.mode,
      });
      if (!started) return null;
      if (typeof started.grantId === "string") {
        return formatMediaGrant(started);
      }
      if (typeof started.requestId !== "number") {
        throw canvasError("failed", "desktop.canvas/v1 pickMedia received an invalid response from Rust");
      }
      const requestId = started.requestId;
      const early = earlyMediaResults.get(requestId);
      if (early) {
        earlyMediaResults.delete(requestId);
        clearTimeout(early.timer);
        return new Promise((resolve, reject) => {
          applyMediaPickedPayload(early.payload, resolve, reject);
        });
      }
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          pendingMediaPicks.delete(requestId);
          reject(canvasError("timeout", "desktop.canvas/v1 pickMedia timed out"));
        }, MEDIA_PICK_WAIT_MS);
        timer.unref?.();
        pendingMediaPicks.set(requestId, { resolve, reject, timer, pluginId: info.pluginId });
      });
    },

    listMedia: async (params, caller) => {
      const info = requireCanvasCaller(ctx, caller, "listMedia", ["desktop:media"]);
      const normalized = normalizeMediaGrantParams(params, "listMedia");
      const mediaInfo = await call("listMedia", {
        grantId: normalized.grantId,
        pluginId: info.pluginId,
        isFoundation: info.isFoundation,
      });
      return formatMediaGrant(mediaInfo);
    },

    removeMedia: async (params, caller) => {
      const info = requireCanvasCaller(ctx, caller, "removeMedia", ["desktop:media"]);
      const normalized = normalizeMediaGrantParams(params, "removeMedia");
      const res = await call("removeMedia", {
        grantId: normalized.grantId,
        pluginId: info.pluginId,
        isFoundation: info.isFoundation,
      });
      return { removed: res === true || res?.removed === true };
    },
  });

  ctx.rust.on(GRANT_DECISION_EVENT, (payload) => {
    const pluginId = typeof payload?.pluginId === "string" ? payload.pluginId.trim() : "";
    if (!pluginId || !ctx?.loader) return;
    const event = {
      pluginId,
      requestId: typeof payload?.requestId === "number" ? payload.requestId : null,
      granted: payload?.granted === true,
      reason: typeof payload?.reason === "string" ? payload.reason : null,
    };
    for (const entry of ctx.loader.entries()) {
      const targetId = typeof entry?.options?.id === "string" ? entry.options.id : null;
      if (!targetId || entry?.options?.[TIER] === "restricted") continue;
      const perms = declaredPermissionsOfEntry(entry, SOURCE);
      if (!perms.includes("desktop:layout")) continue;
      if (targetId === pluginId || isFoundationLayer(entry.options)) {
        provider.emitOwn("grantDecision", event, targetId);
      }
    }
  });

  ctx.rust.on(MEDIA_PICKED_EVENT, (payload) => {
    const requestId = typeof payload?.requestId === "number" ? payload.requestId : null;
    if (requestId === null) return;
    const settled = settleMediaPick(requestId, (waiter) => {
      applyMediaPickedPayload(payload, waiter.resolve, waiter.reject);
    });
    if (!settled) {
      const prev = earlyMediaResults.get(requestId);
      if (prev) clearTimeout(prev.timer);
      const timer = setTimeout(() => earlyMediaResults.delete(requestId), 10_000);
      timer.unref?.();
      earlyMediaResults.set(requestId, { payload, timer });
    }
  });

  if (typeof ctx.effect === "function") {
    ctx.effect(
      () => () => {
        for (const [requestId] of [...pendingMediaPicks.entries()]) {
          settleMediaPick(requestId, (waiter) => {
            waiter.reject(canvasError("failed", "desktop.canvas/v1 host stopped while waiting for media selection"));
          });
        }
        for (const entry of earlyMediaResults.values()) {
          clearTimeout(entry.timer);
        }
        earlyMediaResults.clear();
      },
      "desktop-canvas.media-picks",
    );
  }

  return provider;
}
