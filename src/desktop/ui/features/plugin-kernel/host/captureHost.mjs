import { CAPTURE_FORMATS, CAPTURE_MAX_RECT_SIDE, CAPTURE_MAX_WIDTH, CAPTURE_MIN_WIDTH, captureV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const PERMISSION = "capture:screen";
const PASSED = new Set(["permission-denied", "rate-limited", "forbidden", "bad-params", "not-ready", "not-found", "screen-locked", "too-large", "timeout"]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function captureError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

function fromRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  return captureError(PASSED.has(reason) ? reason : "failed", String(error?.message ?? error), { reason });
}

function lookupCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  const meta = entry?.options?.[SOURCE] ?? null;
  const declared = Array.isArray(meta?.declared?.permissions)
    ? meta.declared.permissions
    : Array.isArray(entry?.options?.permissions)
      ? entry.options.permissions
      : [];
  return {
    pluginId,
    isRestricted: caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted",
    declared: meta?.source === "builtin" || declared.includes(PERMISSION),
  };
}

function requireCapture(ctx, caller, method) {
  const info = lookupCaller(ctx, caller);
  if (info.isRestricted) {
    throw captureError("forbidden", "a plugin installed by hand cannot use capture/v1; install it from the market or trust it on the plugins page");
  }
  if (caller?.window || !info.pluginId) {
    throw captureError("forbidden", `capture/v1 ${method} is only available to a plugin's host part; its window asks its own host part instead`);
  }
  if (!info.declared) {
    throw captureError("permission-undeclared", `capture/v1 ${method} requires "${PERMISSION}" in fuyu.permissions`, { permission: PERMISSION });
  }
  return info;
}

export function normalizeCaptureParams(params) {
  if (params === undefined || params === null) return {};
  const allowed = ["displayId", "rect", "maxWidth", "format", "quality"];
  if (!isObject(params) || !Object.keys(params).every((key) => allowed.includes(key))) {
    throw captureError("bad-params", "capture/v1 capture takes { displayId?, rect?, maxWidth?, format?, quality? }");
  }
  const out = {};
  if (params.displayId !== undefined) {
    if (typeof params.displayId !== "string" || params.displayId.trim() === "") {
      throw captureError("bad-params", "capture/v1 displayId must be a non-empty string");
    }
    out.displayId = params.displayId.trim();
  }
  if (params.rect !== undefined) {
    const r = params.rect;
    const ok =
      isObject(r) &&
      Object.keys(r).every((key) => key === "x" || key === "y" || key === "width" || key === "height") &&
      Number.isInteger(r.x) &&
      Number.isInteger(r.y) &&
      Number.isInteger(r.width) &&
      Number.isInteger(r.height) &&
      r.width >= 1 &&
      r.width <= CAPTURE_MAX_RECT_SIDE &&
      r.height >= 1 &&
      r.height <= CAPTURE_MAX_RECT_SIDE;
    if (!ok) {
      throw captureError("bad-params", `capture/v1 rect must be { x, y, width, height } with integers and width/height in 1..${CAPTURE_MAX_RECT_SIDE}`);
    }
    out.rect = { x: r.x, y: r.y, width: r.width, height: r.height };
  }
  if (params.maxWidth !== undefined) {
    if (!Number.isInteger(params.maxWidth) || params.maxWidth < CAPTURE_MIN_WIDTH || params.maxWidth > CAPTURE_MAX_WIDTH) {
      throw captureError("bad-params", `capture/v1 maxWidth must be an integer in ${CAPTURE_MIN_WIDTH}..${CAPTURE_MAX_WIDTH}`);
    }
    out.maxWidth = params.maxWidth;
  }
  if (params.format !== undefined) {
    if (!CAPTURE_FORMATS.includes(params.format)) {
      throw captureError("bad-params", `capture/v1 format must be ${CAPTURE_FORMATS.join(" or ")}`);
    }
    out.format = params.format;
  }
  if (params.quality !== undefined) {
    if (!Number.isInteger(params.quality) || params.quality < 1 || params.quality > 100) {
      throw captureError("bad-params", "capture/v1 quality must be an integer in 1..100");
    }
    out.quality = params.quality;
  }
  return out;
}

export function provideCaptureService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`capture.${method}`, params).catch((error) => {
      throw fromRust(error);
    });

  return ctx.services.provide(captureV1, {
    permissions: async (_params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (!info.pluginId || info.isRestricted) return { declared: info.declared, granted: false, osReady: true };
      const status = await call("permissions", { pluginId: info.pluginId, restricted: false });
      return { declared: info.declared, granted: status?.granted === true, osReady: status?.osReady !== false };
    },
    displays: async (_params, caller) => {
      const info = requireCapture(ctx, caller, "displays");
      return call("displays", { pluginId: info.pluginId, restricted: info.isRestricted });
    },
    targets: async (_params, caller) => {
      const info = requireCapture(ctx, caller, "targets");
      return call("targets", { pluginId: info.pluginId, restricted: info.isRestricted });
    },
    capture: async (params, caller) => {
      const info = requireCapture(ctx, caller, "capture");
      const normalized = normalizeCaptureParams(params);
      return call("capture", { pluginId: info.pluginId, restricted: info.isRestricted, ...normalized });
    },
  });
}
