import { existsSync, readFileSync, realpathSync, statSync } from "node:fs";
import { extname, isAbsolute, join, relative } from "node:path";
import { VIEW_PROTOCOL_VERSION, adaptViewForSurface, resolveViewText, validateViewDocument } from "@fuyu/plugin-view";
import { defineService } from "../services.mjs";
import { SOURCE } from "../host/sources.mjs";
import { INTERNAL } from "../host/status.mjs";
import { serviceError } from "../host/services.mjs";

export const MACOS_WIDGETS_SERVICE_NAME = "macos-widgets/v1";
export const MACOS_WIDGET_SURFACE = "macos-widget";
export const MACOS_WIDGET_CARD_ID_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;
const MAX_INLINE_ICON_BYTES = 2 * 1024 * 1024;
const ALLOWED_HOST_CALLER_WINDOWS = new Set(["worker", "process"]);

const RASTER_MIME_BY_EXT = Object.freeze({
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".gif": "image/gif",
  ".webp": "image/webp",
});

export const macosWidgetsDef = defineService(MACOS_WIDGETS_SERVICE_NAME, {
  methods: {
    setView: {},
    removeView: {},
    clear: {},
  },
  events: {},
});

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const fail = (code, message, data) => serviceError(code, `macos-widgets/v1: ${message}`, data);

function collectCommandDispatches(node, out) {
  if (!isObject(node)) return;
  if (isObject(node.dispatch) && node.dispatch.kind === "command" && typeof node.dispatch.command === "string") {
    out.push(node.dispatch.command);
  }
  for (const value of Object.values(node)) {
    if (Array.isArray(value)) {
      for (const item of value) collectCommandDispatches(item, out);
    } else if (isObject(value)) {
      collectCommandDispatches(value, out);
    }
  }
}

function insideRoot(root, file) {
  const rel = relative(root, file);
  return Boolean(rel) && !rel.startsWith("..") && !isAbsolute(rel);
}

function inlineRelativeAssetUrl(url, pluginRoot) {
  if (!pluginRoot || typeof url !== "string") return url;
  const trimmed = url.trim();
  if (!trimmed || trimmed.includes(":") || trimmed.startsWith("/") || trimmed.includes("..")) return url;
  const ext = extname(trimmed).toLowerCase();
  const mime = RASTER_MIME_BY_EXT[ext];
  if (!mime) return undefined;
  try {
    const normalizedRoot = realpathSync(pluginRoot);
    const candidate = join(normalizedRoot, ...trimmed.replace(/^\.\//, "").split("/"));
    if (!existsSync(candidate)) return undefined;
    const resolved = realpathSync(candidate);
    if (!insideRoot(normalizedRoot, resolved)) return undefined;
    const st = statSync(resolved);
    if (!st.isFile() || st.size <= 0 || st.size > MAX_INLINE_ICON_BYTES) return undefined;
    const b64 = readFileSync(resolved).toString("base64");
    return `data:${mime};base64,${b64}`;
  } catch {
    return undefined;
  }
}

function mapViewIcons(node, pluginRoot) {
  if (Array.isArray(node)) return node.map((item) => mapViewIcons(item, pluginRoot));
  if (!isObject(node)) return node;
  const next = {};
  for (const [key, value] of Object.entries(node)) {
    if (key === "icon" && isObject(value) && typeof value.url === "string" && !value.url.includes(":")) {
      const inlined = inlineRelativeAssetUrl(value.url, pluginRoot);
      if (inlined !== undefined) next.icon = { url: inlined };
      continue;
    }
    next[key] = mapViewIcons(value, pluginRoot);
  }
  return next;
}

export class PluginMacosWidgets {
  constructor({ services }) {
    this.services = services;
    this.ctx = null;
    this.rpc = null;
    this.handle = null;
    this.lastSent = new Map();
    this.lastInstalledKey = null;
  }

  install(ctx) {
    this.ctx = ctx;
    if (this.services) {
      this.handle = this.services.provideBuiltin(ctx, macosWidgetsDef, {
        setView: (params, caller) => this.setView(params, caller),
        removeView: (params, caller) => this.removeView(params, caller),
        clear: (_params, caller) => this.clear(caller),
      });
    }
    const offStatus = ctx.on("internal/status", () => void this.reconcileInstalled());
    const offDispose = ctx.on("loader/entry-dispose", () => void this.reconcileInstalled());
    return () => {
      offStatus();
      offDispose();
      this.lastSent.clear();
      void this.handle?.dispose();
    };
  }

  attach(rpc) {
    this.rpc = rpc;
    void this.reconcileInstalled();
  }

  localeOf() {
    return typeof this.ctx?.locale?.current === "function" ? this.ctx.locale.current() : "zh-CN";
  }

  requireAuthorizedPlugin(caller) {
    if (caller?.window && !ALLOWED_HOST_CALLER_WINDOWS.has(caller.window)) {
      throw fail("forbidden", "only a plugin host entry can publish macOS widget snapshots");
    }
    const pluginId = typeof caller?.plugin === "string" && caller.plugin.trim() ? caller.plugin.trim() : null;
    if (!pluginId) {
      throw fail("forbidden", "requires an authenticated plugin caller");
    }
    const entry = [...(this.ctx?.loader?.entries() ?? [])].find((item) => item?.options?.id === pluginId) ?? null;
    const meta = entry?.options?.[SOURCE] ?? null;
    const declared = meta?.declared ?? null;
    const surfaces = declared?.surfaces ?? meta?.surfaces ?? [];
    if (!Array.isArray(surfaces) || !surfaces.includes(MACOS_WIDGET_SURFACE)) {
      throw fail("surface-undeclared", `add "${MACOS_WIDGET_SURFACE}" to fuyu.surfaces in package.json before calling setView`, {
        plugin: pluginId,
        surface: MACOS_WIDGET_SURFACE,
      });
    }
    const locale = this.localeOf();
    const pluginName = resolveViewText(meta?.displayName, locale, pluginId);
    return {
      pluginId,
      pluginName,
      pluginRoot: meta?.root ?? null,
      commands: Array.isArray(declared?.commands) ? declared.commands : (meta?.commands ?? []).map((cmd) => cmd.id),
      locale,
    };
  }

  async setView(params, caller) {
    const info = this.requireAuthorizedPlugin(caller);
    if (!isObject(params) || !isObject(params.view)) {
      throw fail("bad-params", "setView requires { cardId?, view }");
    }
    const rawCardId = params.cardId ?? params.view.id ?? "default";
    if (typeof rawCardId !== "string" || !MACOS_WIDGET_CARD_ID_RE.test(rawCardId)) {
      throw fail("bad-params", "cardId must be 1-64 characters of letters, digits, '.', '_' or '-'");
    }
    if (params.view.protocol !== VIEW_PROTOCOL_VERSION) {
      throw fail("bad-params", `view.protocol must be "${VIEW_PROTOCOL_VERSION}"`);
    }
    const checked = validateViewDocument(params.view);
    if (!checked.ok) {
      const first = checked.errors[0];
      throw fail("bad-params", `${first?.path ?? "view"}: ${first?.message ?? "invalid fuyu-view/v1 document"}`);
    }
    const referencedCommands = [];
    collectCommandDispatches(params.view, referencedCommands);
    for (const cmd of referencedCommands) {
      if (!info.commands.includes(cmd)) {
        throw fail("bad-params", `command ${JSON.stringify(cmd)} is not declared in fuyu.commands of ${info.pluginId}`);
      }
    }
    const resolvedDoc = mapViewIcons(
      {
        ...params.view,
        id: rawCardId,
        ...(params.title !== undefined ? { title: params.title } : {}),
        ...(params.subtitle !== undefined ? { subtitle: params.subtitle } : {}),
      },
      info.pluginRoot,
    );
    const variants = {
      small: adaptViewForSurface(resolvedDoc, MACOS_WIDGET_SURFACE, { size: "small", locale: info.locale }).view,
      medium: adaptViewForSurface(resolvedDoc, MACOS_WIDGET_SURFACE, { size: "medium", locale: info.locale }).view,
      large: adaptViewForSurface(resolvedDoc, MACOS_WIDGET_SURFACE, { size: "large", locale: info.locale }).view,
    };
    const dedupKey = `${info.pluginId}::${rawCardId}`;
    const serialized = JSON.stringify({ locale: info.locale, variants });
    if (this.lastSent.get(dedupKey) === serialized) {
      return { accepted: true, coalesced: true };
    }
    const reply = await this.callRust("pluginKernel.macosWidgetSetView", {
      pluginId: info.pluginId,
      pluginName: info.pluginName,
      cardId: rawCardId,
      locale: info.locale,
      variants,
    });
    this.lastSent.set(dedupKey, serialized);
    return { accepted: true, ...(isObject(reply) ? reply : {}) };
  }

  async removeView(params, caller) {
    const info = this.requireAuthorizedPlugin(caller);
    const rawCardId = params?.cardId ?? "default";
    if (typeof rawCardId !== "string" || !MACOS_WIDGET_CARD_ID_RE.test(rawCardId)) {
      throw fail("bad-params", "cardId must be 1-64 characters of letters, digits, '.', '_' or '-'");
    }
    this.lastSent.delete(`${info.pluginId}::${rawCardId}`);
    const reply = await this.callRust("pluginKernel.macosWidgetRemoveView", {
      pluginId: info.pluginId,
      cardId: rawCardId,
    });
    return { removed: Boolean(reply?.removed ?? true) };
  }

  async clear(caller) {
    const info = this.requireAuthorizedPlugin(caller);
    for (const key of [...this.lastSent.keys()]) {
      if (key.startsWith(`${info.pluginId}::`)) this.lastSent.delete(key);
    }
    const reply = await this.callRust("pluginKernel.macosWidgetRemoveView", {
      pluginId: info.pluginId,
      cardId: null,
    });
    return { cleared: Boolean(reply?.removed ?? true) };
  }

  async reconcileInstalled() {
    if (!this.rpc || !this.ctx?.loader) return;
    const entries = [...this.ctx.loader.entries()].filter((entry) => !INTERNAL.has(entry?.options?.name));
    if (entries.length === 0) return;
    const installedPluginIds = entries
      .filter((entry) => !entry?.options?.[SOURCE]?.rejected?.missing)
      .map((entry) => entry?.options?.id)
      .filter((id) => typeof id === "string" && id.length > 0)
      .sort();
    const key = JSON.stringify(installedPluginIds);
    if (key === this.lastInstalledKey) return;
    this.lastInstalledKey = key;
    for (const cacheKey of [...this.lastSent.keys()]) {
      const [owner] = cacheKey.split("::");
      if (!installedPluginIds.includes(owner)) this.lastSent.delete(cacheKey);
    }
    try {
      await this.rpc.call("pluginKernel.macosWidgetReconcile", {
        installedPluginIds,
        locale: this.localeOf(),
      });
    } catch {
      return;
    }
  }

  async callRust(method, params) {
    if (!this.rpc) return { supported: false };
    try {
      return await this.rpc.call(method, params);
    } catch (error) {
      const code = typeof error?.code === "string" && error.code ? error.code : "failed";
      throw fail(code, String(error?.message ?? error));
    }
  }
}
