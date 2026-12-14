import { SOURCE } from "../host/sources-key.mjs";

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

export function pluginMeta(ctx, plugin) {
  const entry = ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === plugin) : null;
  return entry?.options?.[SOURCE] ?? null;
}

export function pluginName(ctx, plugin) {
  const name = pluginMeta(ctx, plugin)?.displayName;
  if (typeof name === "string") return name || null;
  if (!isObject(name)) return null;
  const order = String(ctx.locale?.current ?? "zh-CN").toLowerCase().startsWith("zh") ? ["zh-CN", "en"] : ["en", "zh-CN"];
  return order.map((key) => name[key]).find((value) => typeof value === "string" && value !== "") ?? null;
}
