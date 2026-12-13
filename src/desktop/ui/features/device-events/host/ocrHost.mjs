import { OCR_MAX_INPUT_BYTES, ocrV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const PERMISSION = "ocr:read";
const PASSED = new Set(["permission-denied", "rate-limited", "forbidden", "bad-params", "not-found", "too-large", "timeout"]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function ocrError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

function fromRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  return ocrError(PASSED.has(reason) ? reason : "failed", String(error?.message ?? error), { reason });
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

export function normalizeOcrInput(params, method) {
  if (!isObject(params) || !Object.keys(params).every((key) => key === "imageDataUrl" || key === "path")) {
    throw ocrError("bad-params", `ocr/v1 ${method} takes { imageDataUrl } or { path }`);
  }
  const hasUrl = params.imageDataUrl !== undefined;
  const hasPath = params.path !== undefined;
  if (hasUrl === hasPath) {
    throw ocrError("bad-params", `ocr/v1 ${method} requires either imageDataUrl or path (not both)`);
  }
  if (hasUrl) {
    if (typeof params.imageDataUrl !== "string" || !params.imageDataUrl.startsWith("data:image/")) {
      throw ocrError("bad-params", `ocr/v1 ${method} imageDataUrl must be a base64 data:image/* URL`);
    }
    if (params.imageDataUrl.length > OCR_MAX_INPUT_BYTES * 2) {
      throw ocrError("too-large", `ocr/v1 ${method} imageDataUrl exceeds the size limit`);
    }
    return { imageDataUrl: params.imageDataUrl };
  }
  if (typeof params.path !== "string" || params.path.trim() === "") {
    throw ocrError("bad-params", `ocr/v1 ${method} path must be a non-empty file path`);
  }
  return { path: params.path.trim() };
}

function requireOcr(ctx, caller, input, method) {
  const info = lookupCaller(ctx, caller);
  const fromWindow = Boolean(caller?.window) && caller.window !== PEER_WINDOW;
  if (fromWindow || !info.pluginId) {
    throw ocrError("forbidden", `ocr/v1 ${method} is only available to a plugin's host part; its window asks its own host part instead`);
  }
  if (!info.declared) {
    throw ocrError("permission-undeclared", `ocr/v1 ${method} requires "${PERMISSION}" in fuyu.permissions`, { permission: PERMISSION });
  }
  if (info.isRestricted && input.path !== undefined) {
    throw ocrError("forbidden", "a plugin installed by hand cannot run OCR on local file paths; pass imageDataUrl or trust the plugin on the plugins page");
  }
  return info;
}

export function provideOcrService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`ocr.${method}`, params).catch((error) => {
      throw fromRust(error);
    });

  return ctx.services.provide(ocrV1, {
    recognize: async (params, caller) => {
      const input = normalizeOcrInput(params, "recognize");
      const info = requireOcr(ctx, caller, input, "recognize");
      return call("recognize", { pluginId: info.pluginId, restricted: info.isRestricted, ...input });
    },
    readQr: async (params, caller) => {
      const input = normalizeOcrInput(params, "readQr");
      const info = requireOcr(ctx, caller, input, "readQr");
      return call("readQr", { pluginId: info.pluginId, restricted: info.isRestricted, ...input });
    },
  });
}
