import { existsSync, readFileSync, realpathSync, statSync } from "node:fs";
import { extname, isAbsolute, join, relative } from "node:path";
import { VIEW_PROTOCOL_VERSION, adaptViewForSurface, resolveViewText, validateViewDocument } from "@fuyu/plugin-view";
import { commandsV1, defineService } from "../services.mjs";
import { SOURCE } from "../host/sources.mjs";
import { setOwn } from "../host/object-keys.mjs";
import { runForUser } from "../host/origin.mjs";
import { INTERNAL } from "../host/status.mjs";
import { serviceError } from "../host/services.mjs";

export const MACOS_WIDGETS_SERVICE_NAME = "macos-widgets/v1";
export const MACOS_WIDGET_SURFACE = "macos-widget";
export const MACOS_WIDGET_CARD_ID_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;
export const MAX_WIDGET_CARDS_PER_PLUGIN = 8;
export const MAX_CACHED_WIDGET_CARDS = 64;
const MAX_INLINE_ICON_BYTES = 512 * 1024;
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
    setOwn(next, key, mapViewIcons(value, pluginRoot));
  }
  return next;
}

function extractWidgetCommands(meta, declared) {
  if (Array.isArray(declared?.widgetCommands)) return declared.widgetCommands;
  return (meta?.commands ?? [])
    .filter((cmd) => isObject(cmd) && Array.isArray(cmd.surfaces) && cmd.surfaces.includes(MACOS_WIDGET_SURFACE))
    .map((cmd) => cmd.id);
}

export class PluginMacosWidgets {
  constructor({ services, platform = process.platform }) {
    this.services = services;
    this.platform = platform;
    this.ctx = null;
    this.rpc = null;
    this.handle = null;
    this.lastSent = new Map();
    this.bridgeUnsupported = false;
    this.lastInstalledKey = null;
    this.reconcileQueued = false;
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
    rpc.handle("macosWidgetAction", (params) => runForUser(() => this.runWidgetAction(params)));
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
      widgetCommands: extractWidgetCommands(meta, declared),
      locale,
    };
  }

  rememberSent(dedupKey, pluginId, serialized) {
    if (!this.lastSent.has(dedupKey)) {
      let pluginCount = 0;
      for (const existing of this.lastSent.keys()) {
        if (existing.startsWith(`${pluginId}::`)) pluginCount += 1;
      }
      if (pluginCount >= MAX_WIDGET_CARDS_PER_PLUGIN) {
        throw fail("card-limit", `at most ${MAX_WIDGET_CARDS_PER_PLUGIN} macOS widget cards per plugin`);
      }
      while (this.lastSent.size >= MAX_CACHED_WIDGET_CARDS) {
        const oldest = this.lastSent.keys().next().value;
        if (oldest === undefined) break;
        this.lastSent.delete(oldest);
      }
    } else {
      this.lastSent.delete(dedupKey);
    }
    this.lastSent.set(dedupKey, serialized);
  }

  async setView(params, caller) {
    const info = this.requireAuthorizedPlugin(caller);
    if (this.platform !== "darwin" || this.bridgeUnsupported) {
      return { accepted: false, supported: false };
    }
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
      if (!info.widgetCommands.includes(cmd)) {
        throw fail(
          "command-not-widget-declared",
          `command ${JSON.stringify(cmd)} must declare "${MACOS_WIDGET_SURFACE}" in fuyu.commands[].surfaces of ${info.pluginId}`,
          { plugin: info.pluginId, command: cmd },
        );
      }
    }
    const dedupKey = `${info.pluginId}::${rawCardId}`;
    if (!this.lastSent.has(dedupKey)) {
      let pluginCount = 0;
      for (const existing of this.lastSent.keys()) {
        if (existing.startsWith(`${info.pluginId}::`)) pluginCount += 1;
      }
      if (pluginCount >= MAX_WIDGET_CARDS_PER_PLUGIN) {
        throw fail("card-limit", `at most ${MAX_WIDGET_CARDS_PER_PLUGIN} macOS widget cards per plugin`);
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
    if (isObject(reply) && reply.supported === false) {
      this.bridgeUnsupported = true;
      return { accepted: false, supported: false };
    }
    this.rememberSent(dedupKey, info.pluginId, serialized);
    return { accepted: true, ...(isObject(reply) ? reply : {}) };
  }

  async removeView(params, caller) {
    const info = this.requireAuthorizedPlugin(caller);
    if (this.platform !== "darwin") {
      return { removed: false, supported: false };
    }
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
    if (this.platform !== "darwin") {
      return { cleared: false, supported: false };
    }
    for (const key of [...this.lastSent.keys()]) {
      if (key.startsWith(`${info.pluginId}::`)) this.lastSent.delete(key);
    }
    const reply = await this.callRust("pluginKernel.macosWidgetRemoveView", {
      pluginId: info.pluginId,
      cardId: null,
    });
    return { cleared: Boolean(reply?.removed ?? true) };
  }

  async runWidgetAction(params = {}) {
    const pluginId = typeof params?.pluginId === "string" ? params.pluginId.trim() : "";
    const command = typeof params?.command === "string" ? params.command.trim() : "";
    if (!pluginId || !command) {
      throw fail("bad-params", "macosWidgetAction requires { pluginId, command }");
    }
    const entry = [...(this.ctx?.loader?.entries() ?? [])].find((item) => !INTERNAL.has(item?.options?.name) && item?.options?.id === pluginId) ?? null;
    const meta = entry?.options?.[SOURCE] ?? null;
    if (!entry || entry.options.disabled === true || meta?.rejected) {
      throw fail("unavailable", `plugin ${pluginId} is not active`);
    }
    const declared = meta?.declared ?? null;
    const surfaces = declared?.surfaces ?? meta?.surfaces ?? [];
    const widgetCommands = extractWidgetCommands(meta, declared);
    if (!Array.isArray(surfaces) || !surfaces.includes(MACOS_WIDGET_SURFACE) || !widgetCommands.includes(command)) {
      throw fail("forbidden", `command ${JSON.stringify(command)} is not declared for "${MACOS_WIDGET_SURFACE}" by ${pluginId}`, {
        plugin: pluginId,
        command,
      });
    }
    const commands = this.ctx?.services?.get(commandsV1);
    if (!commands) {
      throw fail("not-ready", "commands/v1 is not available");
    }
    return commands.run({ plugin: pluginId, command, args: params?.args });
  }

  async reconcileInstalled() {
    if (this.platform !== "darwin" || !this.rpc || !this.ctx?.loader) return;
    const pendingTasks = typeof this.ctx.loader.getTasks === "function" ? this.ctx.loader.getTasks() : [];
    if (Array.isArray(pendingTasks) && pendingTasks.length > 0) {
      if (!this.reconcileQueued) {
        this.reconcileQueued = true;
        void Promise.allSettled(pendingTasks).then(() => {
          this.reconcileQueued = false;
          void this.reconcileInstalled();
        });
      }
      return;
    }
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
