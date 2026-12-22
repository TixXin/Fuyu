import { join } from "node:path";
import { pluginWindowsV1 } from "../services.mjs";
import { noteService } from "./access.mjs";
import { pluginId } from "./clients.mjs";
import { assertSafeKey } from "./object-keys.mjs";
import { entryOf, installInjectableAccessor } from "./owner.mjs";
import { assertFuyuWindow, pluginCallerOf } from "./service-callers.mjs";
import { serviceError } from "./services.mjs";
import { carriedToSpare, followOpened, installWindowCarry, windowRevision } from "./windows-carry.mjs";
import {
  DEFAULT_RULES, MAX_WINDOWS_PER_PLUGIN, MAX_WINDOWS_TOTAL, WINDOW_RULES_FILE,
  applyGuardrails, buildOpenRpcSpec, buildUpdateRpcPatch, followUser, normalizeAnchor,
  normalizeDisplayId, normalizeInteractiveRects, normalizeLayer, normalizeOpacity,
  normalizeOwnerWidgetInstanceId, readRulesFile, requireAboveFullscreenPermission,
  syncSuppressed, writeRulesFile,
} from "./windowsHelpers.mjs";

export { MAX_WINDOWS_PER_PLUGIN, MAX_WINDOWS_TOTAL, WINDOW_RULES_FILE };

export class PluginWindows {
  constructor({ dir, services, usage = null }) {
    this.file = join(dir, WINDOW_RULES_FILE);
    this.services = services;
    this.usage = usage;
    this.ctx = null;
    this.rpc = null;
    this.handle = null;
    this.rules = readRulesFile(this.file);
    this.windows = new Map();
    this.listeners = new Map();
  }

  install(ctx) {
    this.ctx = ctx;
    const manager = this;
    const unaccess = installInjectableAccessor(ctx, "windows", function () {
      const caller = this;
      return Object.freeze({
        create: (spec) => manager.create(caller, spec),
        update: (id, patch) => manager.update(caller, id, patch),
        show: (id) => manager.show(caller, id),
        hide: (id) => manager.hide(caller, id),
        focus: (id) => manager.focus(caller, id),
        close: (id) => manager.close(caller, id),
        list: () => manager.listForPlugin(caller),
        onEvent: (listener) => manager.onEvent(caller, listener),
      });
    });
    if (this.services) {
      this.handle = this.services.provideBuiltin(ctx, pluginWindowsV1, {
        getRules: (params, caller) => this.getRules(params, caller),
        setRules: (params, caller) => this.setRules(params, caller),
        list: (params, caller) => this.listAll(params, caller),
      });
    }
    const uncarry = installWindowCarry(this, ctx);
    return () => {
      void uncarry();
      void unaccess();
      void this.handle?.dispose();
    };
  }

  attach(rpc) {
    this.rpc = rpc;
    rpc.handle("windowEvent", (params) => this.deliverEvent(params));
  }

  async callRpc(method, params) {
    if (!this.rpc) return null;
    try {
      return await this.rpc.call(method, params);
    } catch (error) {
      if (error?.code === "no-method" || error?.code === "peer-gone") return null;
      throw error;
    }
  }

  rulesFor(id) {
    return { ...DEFAULT_RULES, ...(this.rules[id] ?? {}) };
  }

  totalCount() {
    let total = 0;
    for (const map of this.windows.values()) total += map.size;
    return total;
  }

  async create(ctx, spec = {}) {
    const owner = pluginId(ctx);
    const id = spec?.id;
    if (typeof id !== "string" || id.trim() === "") {
      throw serviceError("bad-params", "ctx.windows.create needs a non-empty window id");
    }
    const title = typeof spec?.title === "string" && spec.title.trim() !== "" ? spec.title : id;
    const bucket = this.windows.get(owner) ?? new Map();
    if (!bucket.has(id)) {
      const spare = bucket.size >= MAX_WINDOWS_PER_PLUGIN ? carriedToSpare(bucket) : null;
      if (spare) await this.close(ctx, spare);
      if (bucket.size >= MAX_WINDOWS_PER_PLUGIN) {
        throw serviceError("limit", `plugin ${owner} already has ${MAX_WINDOWS_PER_PLUGIN} open windows`);
      }
      if (this.totalCount() >= MAX_WINDOWS_TOTAL) {
        throw serviceError("limit", `the plugin host already has ${MAX_WINDOWS_TOTAL} open plugin windows`);
      }
    }
    const layer = normalizeLayer(spec.layer);
    const aboveFullscreen = Boolean(spec.aboveFullscreen);
    if (layer === "desktop" && (Boolean(spec.alwaysOnTop) || aboveFullscreen)) {
      throw serviceError("bad-params", 'window layer "desktop" cannot be combined with alwaysOnTop or aboveFullscreen');
    }
    if (aboveFullscreen) requireAboveFullscreenPermission(ctx);
    const opacity = normalizeOpacity(spec.opacity);
    const displayId = normalizeDisplayId(spec.displayId);
    const anchor = normalizeAnchor(spec.anchor);
    const interactiveRects = normalizeInteractiveRects(spec.interactiveRects);
    const ownerWidgetInstanceId = normalizeOwnerWidgetInstanceId(spec.ownerWidgetInstanceId);
    const desired = {
      pluginId: owner,
      id,
      title,
      kind: typeof spec.kind === "string" && spec.kind ? spec.kind : "overlay",
      layer,
      width: typeof spec.width === "number" && spec.width > 0 ? spec.width : 360,
      height: typeof spec.height === "number" && spec.height > 0 ? spec.height : 280,
      x: typeof spec.x === "number" ? spec.x : null,
      y: typeof spec.y === "number" ? spec.y : null,
      alwaysOnTop: Boolean(spec.alwaysOnTop || aboveFullscreen),
      aboveFullscreen,
      nonActivating: Boolean(spec.nonActivating),
      frameless: Boolean(spec.frameless),
      contentProtected: Boolean(spec.contentProtected),
      opacity,
      displayId,
      anchor,
      interactiveRects,
      clickThrough: Boolean(spec.clickThrough),
      resizable: Boolean(spec.resizable),
      visible: spec.visible === undefined ? true : Boolean(spec.visible),
      focusable: spec.focusable === undefined ? true : Boolean(spec.focusable),
      ...(ownerWidgetInstanceId ? { ownerWidgetInstanceId } : {}),
    };
    const record = this.track(ctx, owner, id, desired);
    const opened = await this.callRpc("pluginKernel.windowOpen", { spec: buildOpenRpcSpec(owner, id, record.state, windowRevision(entryOf(ctx))) });
    noteService(owner, "plugin-windows/v1", "create");
    followOpened(record, opened);
    syncSuppressed(record, opened);
    this.emitChanged(owner);
    return { ...record.state };
  }

  track(ctx, owner, id, desired) {
    let bucket = this.windows.get(owner);
    if (!bucket) this.windows.set(owner, (bucket = new Map()));
    const record = { id, desired, state: applyGuardrails(desired, this.rulesFor(owner)) };
    record.stopEffect = ctx.effect(() => {
      bucket.set(id, record);
      return () => {
        if (bucket.get(id) !== record) return;
        bucket.delete(id);
        if (bucket.size === 0 && this.windows.get(owner) === bucket) this.windows.delete(owner);
        void this.callRpc("pluginKernel.windowControl", { pluginId: owner, windowId: id, action: "close" }).catch(() => {});
        this.emitChanged(owner);
      };
    }, `ctx.windows.create(${id})`);
    return record;
  }

  requireWindow(ctx, id) {
    if (typeof id !== "string" || !id) throw serviceError("bad-params", "window id is required");
    const owner = pluginId(ctx);
    const record = this.windows.get(owner)?.get(id);
    if (!record) throw serviceError("not-found", `window ${id} is not open for ${owner}`, { pluginId: owner, windowId: id });
    return { owner, record };
  }

  async update(ctx, id, patch = {}) {
    const { owner, record } = this.requireWindow(ctx, id);
    const nextLayer = patch?.layer !== undefined ? normalizeLayer(patch.layer, record.desired.layer) : record.desired.layer;
    const nextAboveFullscreen =
      typeof patch?.aboveFullscreen === "boolean" ? patch.aboveFullscreen : nextLayer === "desktop" ? false : record.desired.aboveFullscreen;
    const nextAlwaysOnTop =
      typeof patch?.alwaysOnTop === "boolean"
        ? patch.alwaysOnTop
        : nextLayer === "desktop"
          ? false
          : nextAboveFullscreen || record.desired.alwaysOnTop;
    if (nextLayer === "desktop" && (nextAlwaysOnTop || nextAboveFullscreen)) {
      throw serviceError("bad-params", 'window layer "desktop" cannot be combined with alwaysOnTop or aboveFullscreen');
    }
    if (patch?.aboveFullscreen === true) requireAboveFullscreenPermission(ctx);
    const nextOpacity = patch?.opacity !== undefined ? normalizeOpacity(patch.opacity, record.desired.opacity) : record.desired.opacity;
    const nextDisplayId = patch?.displayId !== undefined ? normalizeDisplayId(patch.displayId, record.desired.displayId) : record.desired.displayId;
    const nextAnchor = patch?.anchor !== undefined ? normalizeAnchor(patch.anchor, record.desired.anchor) : record.desired.anchor;
    const nextInteractiveRects =
      patch?.interactiveRects !== undefined ? normalizeInteractiveRects(patch.interactiveRects, record.desired.interactiveRects) : record.desired.interactiveRects;
    if (typeof patch?.title === "string") record.desired.title = patch.title;
    if (patch?.layer !== undefined) record.desired.layer = nextLayer;
    if (typeof patch?.width === "number" && patch.width > 0) record.desired.width = patch.width;
    if (typeof patch?.height === "number" && patch.height > 0) record.desired.height = patch.height;
    if (patch?.x === null || typeof patch?.x === "number") record.desired.x = patch.x;
    if (patch?.y === null || typeof patch?.y === "number") record.desired.y = patch.y;
    record.desired.alwaysOnTop = nextAlwaysOnTop;
    record.desired.aboveFullscreen = nextAboveFullscreen;
    if (typeof patch?.nonActivating === "boolean") record.desired.nonActivating = patch.nonActivating;
    if (typeof patch?.frameless === "boolean") record.desired.frameless = patch.frameless;
    if (typeof patch?.contentProtected === "boolean") record.desired.contentProtected = patch.contentProtected;
    record.desired.opacity = nextOpacity;
    record.desired.displayId = nextDisplayId;
    record.desired.anchor = nextAnchor;
    record.desired.interactiveRects = nextInteractiveRects;
    if (typeof patch?.clickThrough === "boolean") record.desired.clickThrough = patch.clickThrough;
    if (typeof patch?.resizable === "boolean") record.desired.resizable = patch.resizable;
    if (typeof patch?.visible === "boolean") record.desired.visible = patch.visible;
    if (typeof patch?.focusable === "boolean") record.desired.focusable = patch.focusable;
    record.state = applyGuardrails(record.desired, this.rulesFor(owner));
    const applied = buildUpdateRpcPatch(patch, record.state);
    const updated = await this.callRpc("pluginKernel.windowControl", { pluginId: owner, windowId: id, action: "update", ...applied });
    noteService(owner, "plugin-windows/v1", "update");
    syncSuppressed(record, updated);
    this.emitChanged(owner);
    return { ...record.state };
  }

  async show(ctx, id) {
    const { owner, record } = this.requireWindow(ctx, id);
    noteService(owner, "plugin-windows/v1", "show");
    record.desired.visible = true;
    record.state = applyGuardrails(record.desired, this.rulesFor(owner));
    if (record.state.visible) {
      const shown = await this.callRpc("pluginKernel.windowControl", { pluginId: owner, windowId: id, action: "show" });
      syncSuppressed(record, shown);
    }
    this.emitChanged(owner);
    return { ...record.state };
  }

  async hide(ctx, id) {
    const { owner, record } = this.requireWindow(ctx, id);
    noteService(owner, "plugin-windows/v1", "hide");
    record.desired.visible = false;
    record.state.visible = false;
    delete record.state.suppressed;
    await this.callRpc("pluginKernel.windowControl", { pluginId: owner, windowId: id, action: "hide" });
    this.emitChanged(owner);
    return { ...record.state };
  }

  async focus(ctx, id) {
    const { owner, record } = this.requireWindow(ctx, id);
    noteService(owner, "plugin-windows/v1", "focus");
    if (record.state.visible) {
      const focused = await this.callRpc("pluginKernel.windowControl", { pluginId: owner, windowId: id, action: "focus" });
      syncSuppressed(record, focused);
    }
    return { ...record.state };
  }

  async close(ctx, id) {
    if (typeof id !== "string" || !id) throw serviceError("bad-params", "window id is required");
    const owner = pluginId(ctx);
    const bucket = this.windows.get(owner);
    const record = bucket?.get(id);
    if (!record) return { closed: false };
    noteService(owner, "plugin-windows/v1", "close");
    bucket.delete(id);
    if (bucket.size === 0 && this.windows.get(owner) === bucket) this.windows.delete(owner);
    void record.stopEffect?.();
    await this.callRpc("pluginKernel.windowControl", { pluginId: owner, windowId: id, action: "close" });
    this.emitChanged(owner);
    return { closed: true };
  }

  listForPlugin(ctx) {
    const owner = pluginId(ctx);
    const bucket = this.windows.get(owner);
    return bucket ? [...bucket.values()].map((record) => ({ ...record.state })) : [];
  }

  onEvent(ctx, listener) {
    if (typeof listener !== "function") throw new TypeError("ctx.windows.onEvent needs a listener function");
    const owner = pluginId(ctx);
    const run = this.usage ? this.usage.wrap(owner, listener, "ctx.windows.onEvent()") : listener;
    return ctx.effect(() => {
      let set = this.listeners.get(owner);
      if (!set) this.listeners.set(owner, (set = new Set()));
      const hook = { ctx, run, active: true };
      set.add(hook);
      return () => {
        hook.active = false;
        set.delete(hook);
        if (set.size === 0 && this.listeners.get(owner) === set) this.listeners.delete(owner);
      };
    }, "ctx.windows.onEvent()");
  }

  deliverEvent(params) {
    const owner = params?.pluginId;
    const windowId = params?.windowId;
    if (typeof owner !== "string" || typeof windowId !== "string") return;
    const bucket = this.windows.get(owner);
    const record = bucket?.get(windowId);
    if (record && params.type === "closed") {
      bucket.delete(windowId);
      if (bucket.size === 0 && this.windows.get(owner) === bucket) this.windows.delete(owner);
      void record.stopEffect?.();
      this.emitChanged(owner);
    } else if (record) {
      if (followUser(record, params)) this.emitChanged(owner);
    }
    const hooks = this.listeners.get(owner);
    if (!hooks) return void this.forward?.(owner, params);
    const { pluginId: _pluginId, ...event } = params;
    for (const hook of [...hooks]) {
      if (!hook.active) continue;
      try {
        hook.run(event);
      } catch (error) {
        hook.ctx.logger.error(error);
      }
    }
  }

  getRules(params = {}, caller = null) {
    const id = params?.id;
    if (typeof id !== "string" || !id) throw serviceError("bad-params", "plugin-windows.getRules needs { id }");
    const own = pluginCallerOf(this.ctx, caller);
    if (own && own !== id) throw serviceError("forbidden", "a plugin can only read its own window rules", { plugin: own });
    return this.rulesFor(id);
  }

  async setRules(params = {}, caller = null) {
    assertFuyuWindow(caller, "plugin window rules");
    const id = params?.id;
    if (typeof id !== "string" || !id) throw serviceError("bad-params", "plugin-windows.setRules needs { id }");
    assertSafeKey(id, "plugin-windows.setRules id");
    const prev = this.rulesFor(id);
    const next = {
      disallowAlwaysOnTop: typeof params.disallowAlwaysOnTop === "boolean" ? params.disallowAlwaysOnTop : prev.disallowAlwaysOnTop,
      disallowClickThrough: typeof params.disallowClickThrough === "boolean" ? params.disallowClickThrough : prev.disallowClickThrough,
      hideAll: typeof params.hideAll === "boolean" ? params.hideAll : prev.hideAll,
    };
    if (!next.disallowAlwaysOnTop && !next.disallowClickThrough && !next.hideAll) {
      delete this.rules[id];
    } else {
      this.rules[id] = next;
    }
    writeRulesFile(this.file, this.rules);
    const bucket = this.windows.get(id);
    if (bucket) {
      for (const record of bucket.values()) {
        const before = record.state;
        const after = applyGuardrails(record.desired, next);
        if (before.suppressed === true && after.layer === "desktop" && after.visible) after.suppressed = true;
        record.state = after;
        if (next.hideAll && before.visible) {
          await this.callRpc("pluginKernel.windowControl", { pluginId: id, windowId: record.id, action: "hide" });
        } else if (!next.hideAll && !before.visible && after.visible) {
          const shown = await this.callRpc("pluginKernel.windowControl", { pluginId: id, windowId: record.id, action: "show" });
          syncSuppressed(record, shown);
        }
        if (
          before.alwaysOnTop !== after.alwaysOnTop ||
          before.aboveFullscreen !== after.aboveFullscreen ||
          before.clickThrough !== after.clickThrough ||
          Boolean(before.interactiveRects) !== Boolean(after.interactiveRects)
        ) {
          await this.callRpc("pluginKernel.windowControl", {
            pluginId: id,
            windowId: record.id,
            action: "update",
            alwaysOnTop: after.alwaysOnTop,
            aboveFullscreen: after.aboveFullscreen,
            clickThrough: after.clickThrough,
            ...(Boolean(before.interactiveRects) !== Boolean(after.interactiveRects)
              ? { interactiveRects: after.interactiveRects ?? [] }
              : {}),
          });
        }
      }
    }
    this.emitChanged(id, { id, ...next });
    return { ...next };
  }

  listAll(params = {}, caller = null) {
    const own = pluginCallerOf(this.ctx, caller);
    const filterId = typeof params?.id === "string" && params.id ? params.id : null;
    const items = [];
    for (const [owner, bucket] of this.windows.entries()) {
      if ((filterId && owner !== filterId) || (own && owner !== own)) continue;
      for (const record of bucket.values()) items.push({ ...record.state });
    }
    return { items };
  }

  emitChanged(plugin, rules) {
    this.handle?.emitOwn("changed", { plugin, items: this.listAll({ id: plugin }).items, ...(rules ? { rules } : {}) }, plugin);
  }
}
