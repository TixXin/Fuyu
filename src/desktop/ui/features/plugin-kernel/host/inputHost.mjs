import { INPUT_KEYS, INPUT_MAX_TEXT, INPUT_MODIFIERS, inputV1 } from "@fuyu/plugin-services";
import { fromComputerControlRust } from "./computerControlHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const KEYS = new Map(INPUT_KEYS.map((key) => [key.toLowerCase(), key]));

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function inputError(code, message) {
  return Object.assign(new Error(message), { code });
}

function lookupCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  const isRestricted = caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted";
  const meta = entry?.options?.[SOURCE] ?? null;
  const declared = Array.isArray(meta?.declared?.permissions)
    ? meta.declared.permissions
    : Array.isArray(entry?.options?.permissions)
      ? entry.options.permissions
      : [];
  return { pluginId, isRestricted, declared: declared.includes("input:simulate") };
}

function requireInput(ctx, caller, method) {
  const info = lookupCaller(ctx, caller);
  if (info.isRestricted) {
    throw inputError("forbidden", "a plugin installed by hand cannot use input/v1; install it from the market or trust it on the plugins page");
  }
  if (caller?.window || !info.pluginId) {
    throw inputError("forbidden", `input/v1 ${method} is only available to a plugin's host part; its window asks its own host part instead`);
  }
  if (!info.declared) {
    throw inputError("permission-undeclared", `input/v1 ${method} requires "input:simulate" in fuyu.permissions`);
  }
  return info;
}

export function normalizeKeyTap(params) {
  if (!isObject(params) || typeof params.key !== "string") {
    throw inputError("bad-params", "input/v1 keyTap requires { key, modifiers? }");
  }
  const key = KEYS.get(params.key.toLowerCase());
  if (!key) throw inputError("bad-params", `input/v1 keyTap does not know the key ${JSON.stringify(params.key)}`);
  const modifiers = params.modifiers ?? [];
  if (!Array.isArray(modifiers) || modifiers.some((modifier) => !INPUT_MODIFIERS.includes(modifier))) {
    throw inputError("bad-params", `input/v1 keyTap modifiers are ${INPUT_MODIFIERS.join(", ")}`);
  }
  return { key, modifiers: [...new Set(modifiers)] };
}

export function normalizeTypedText(params) {
  if (!isObject(params) || typeof params.text !== "string" || params.text.length === 0 || [...params.text].length > INPUT_MAX_TEXT) {
    throw inputError("bad-params", `input/v1 typeText requires { text } with 1-${INPUT_MAX_TEXT} characters`);
  }
  return params.text;
}

export function provideInputService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`inputControl.${method}`, params).catch((error) => {
      throw fromComputerControlRust(error);
    });
  return ctx.services.provide(inputV1, {
    permissions: async (_params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (!info.pluginId || info.isRestricted || !info.declared) return { declared: info.declared, granted: false };
      const status = await ctx.rust.call("systemControl.grantStatus", { pluginId: info.pluginId }).catch(() => null);
      return { declared: true, granted: Boolean(status?.input) };
    },
    typeText: (params, caller) => {
      const info = requireInput(ctx, caller, "typeText");
      return call("typeText", { pluginId: info.pluginId, restricted: info.isRestricted, text: normalizeTypedText(params) });
    },
    keyTap: (params, caller) => {
      const info = requireInput(ctx, caller, "keyTap");
      const { key, modifiers } = normalizeKeyTap(params);
      return call("keyTap", { pluginId: info.pluginId, restricted: info.isRestricted, key, modifiers });
    },
  });
}
