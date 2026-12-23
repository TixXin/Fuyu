import { realpathSync, statSync } from "node:fs";
import { basename, dirname, join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { Service } from "cordis";
import { canDeclareSlotPoint } from "@fuyu/plugin-manifest/names";
import { SLOT_SURFACES } from "../protocol.mjs";
import { runAs } from "./access.mjs";
import { fiberEntry } from "./owner.mjs";

const WINDOW = /^[a-z][a-z0-9-]{0,63}$/;
const CLIENT_PERMISSIONS = new Set(["desktop:bounds"]);

function styleFileOf(file) {
  return typeof file === "string" && /\.m?js$/i.test(file) ? file.replace(/\.m?js$/i, ".css") : null;
}

function clientPermissions(permissions) {
  return Array.isArray(permissions) ? permissions.filter((value) => CLIENT_PERMISSIONS.has(value)) : [];
}

function real(file) {
  try {
    return realpathSync(file);
  } catch {
    try {
      return join(realpathSync(dirname(file)), basename(file));
    } catch {
      return file;
    }
  }
}

export function pluginId(ctx) {
  for (let fiber = ctx.fiber; fiber; ) {
    const entry = fiberEntry(fiber);
    if (entry) return entry.options.id;
    const parent = fiber.parent?.fiber;
    if (!parent || parent === fiber) break;
    fiber = parent;
  }
  return ctx.fiber.name;
}

function within(dir, file) {
  const path = relative(dir, file).split(sep).join("/");
  return !path || path.startsWith("../") || path === ".." || /^[a-zA-Z]:/.test(path) ? null : path;
}

export class Clients extends Service {
  constructor(ctx, options) {
    super(ctx, "clients");
    const { root, mounts = [] } = typeof options === "string" ? { root: options } : options;
    this.root = real(root);
    this.mounts = mounts.map(({ prefix, dir }) => ({ prefix, dir: real(dir) }));
    this.entries = new Map();
    this.listeners = new Set();
    this.handlers = new Map();
    this.messages = new Set();
    this.next = 0;
    this.sources = () => [];
    this.declaredKey = "[]";
  }

  useSources(sources) {
    this.sources = sources;
    const off = [
      this.ctx.on("internal/status", () => this.recheck()),
      this.ctx.on("internal/plugin", () => this.recheck()),
      this.ctx.on("plugin-base/gate", () => this.recheck()),
      this.ctx.on("loader/entry-init", () => queueMicrotask(() => this.recheck())),
    ];
    return () => off.forEach((dispose) => dispose());
  }

  recheck() {
    const key = JSON.stringify([
      this.declared().map(({ id, path, version, stylePath, styleVersion, slots, slotPoints, official, desktopWidgets, experimental, permissions }) => [
        id,
        path,
        version,
        stylePath ?? null,
        styleVersion ?? null,
        slots ?? [],
        slotPoints ?? null,
        official ?? false,
        desktopWidgets ?? null,
        experimental ?? [],
        permissions ?? [],
      ]),
      this.dormantSlots(),
      this.slotPoints(),
      this.unreachable(),
      this.heldFolders(),
    ]);
    if (key === this.declaredKey) return;
    this.declaredKey = key;
    this.changed();
  }

  slotSurfaces() {
    const map = new Map(Object.entries(SLOT_SURFACES));
    for (const source of this.sources()) {
      const declared = source.slotPoints;
      if (!declared || typeof declared !== "object") continue;
      for (const [slotName, spec] of Object.entries(declared)) {
        if (!canDeclareSlotPoint(source.id, slotName, { builtin: source.builtin === true, official: Boolean(source.official) })) continue;
        if (spec && typeof spec.surface === "string" && !map.has(slotName)) {
          map.set(slotName, spec.surface);
        }
      }
    }
    return map;
  }

  slotPoints() {
    const out = {};
    for (const source of this.sources()) {
      if (!source.active && !source.dormant) continue;
      const declared = source.slotPoints;
      if (!declared || typeof declared !== "object") continue;
      for (const [slotName, spec] of Object.entries(declared)) {
        if (!canDeclareSlotPoint(source.id, slotName, { builtin: source.builtin === true, official: Boolean(source.official) })) continue;
        if (spec && typeof spec.surface === "string" && !Object.hasOwn(out, slotName)) {
          out[slotName] = { ...spec, owner: source.id, official: Boolean(source.official), active: Boolean(source.active) };
        }
      }
    }
    return out;
  }

  declaredFiles() {
    return this.sources()
      .filter((source) => source.active)
      .flatMap(({ id, clients, slots = [], slotPoints = {}, official = false, desktopWidgets = null, experimental = [], permissions = [] }) =>
        clients.map(({ window, file }) => ({
          plugin: id,
          window,
          file,
          path: this.locate(file),
          slots: [...slots],
          slotPoints: { ...slotPoints },
          official: Boolean(official),
          desktopWidgets,
          experimental: [...experimental],
          permissions: clientPermissions(permissions),
        })));
  }

  declared() {
    return this.declaredFiles().flatMap(({ plugin, window, file, path, slots, slotPoints, official, desktopWidgets, experimental, permissions }) => {
      if (!path) return [];
      let stat;
      try {
        stat = statSync(file);
      } catch {
        return [];
      }
      const style = this.styleOf(file);
      return [
        {
          id: `${plugin}#${window}`,
          plugin,
          window,
          path,
          version: `${stat.size}-${Math.round(stat.mtimeMs)}`,
          ...style,
          ...(slots.length ? { slots } : {}),
          ...(slotPoints && Object.keys(slotPoints).length ? { slotPoints } : {}),
          ...(official ? { official: true } : {}),
          ...(desktopWidgets ? { desktopWidgets } : {}),
          ...(experimental.length ? { experimental } : {}),
          ...(permissions.length ? { permissions } : {}),
        },
      ];
    });
  }

  dormantSlots(window) {
    const surfaces = this.slotSurfaces();
    return this.sources()
      .filter((source) => source.dormant)
      .flatMap((source) => {
        const windows = (source.clients ?? []).map((client) => client.window);
        const slots = [...(source.slots ?? [])];
        if (windows.length === 0 && slots.length === 0 && !source.desktopWidgets) return [];
        if (window) {
          const matchesWindow =
            windows.includes(window) ||
            slots.some((slot) => surfaces.get(slot) === window) ||
            (window === "desktop" && Boolean(source.desktopWidgets));
          if (!matchesWindow) return [];
        }
        return [
          {
            plugin: source.id,
            displayName: source.displayName ?? null,
            icon: source.icon ?? null,
            windows,
            slots,
            ...(source.desktopWidgets ? { desktopWidgets: source.desktopWidgets } : {}),
          },
        ];
      });
  }

  styleOf(file) {
    const cssFile = styleFileOf(file);
    if (!cssFile) return {};
    const stylePath = this.locate(cssFile);
    if (!stylePath) return {};
    try {
      const cssStat = statSync(cssFile);
      if (!cssStat.isFile()) return {};
      return { stylePath, styleVersion: `${cssStat.size}-${Math.round(cssStat.mtimeMs)}` };
    } catch {
      return {};
    }
  }

  unreachable() {
    return this.declaredFiles()
      .filter(({ path }) => !path)
      .map(({ plugin, window, file }) => ({ plugin, window, file }));
  }

  heldFolders() {
    return this.sources()
      .filter((source) => source.held)
      .map(({ dir }) => within(this.root, real(dir)))
      .filter(Boolean)
      .sort();
  }

  roots(entries = this.list()) {
    const used = (prefix) => entries.some((entry) => entry.path.startsWith(`${prefix}/`));
    const roots = new Map();
    for (const { prefix, dir } of this.sources()) {
      if (prefix && !roots.has(prefix) && used(prefix)) roots.set(prefix, dir);
    }
    return [...roots].map(([prefix, dir]) => ({ prefix, dir }));
  }

  handle(method, handler) {
    if (typeof method !== "string" || !method) throw new TypeError("a window method needs a name");
    const key = `${pluginId(this.ctx)}/${method}`;
    return this.ctx.effect(() => {
      if (this.handlers.has(key)) throw new Error(`${key} is already handled`);
      this.handlers.set(key, handler);
      return () => this.handlers.delete(key);
    }, `ctx.clients.handle(${method})`);
  }

  async call(plugin, method, params, window) {
    let handler = this.handlers.get(`${plugin}/${method}`);
    const waking = handler ? null : this.activate?.(plugin);
    if (waking) {
      await waking;
      this.recheck();
      handler = this.handlers.get(`${plugin}/${method}`);
    }
    if (!handler) {
      const remote = this.remote?.(plugin, method, params, window);
      if (remote) return remote;
      throw Object.assign(new Error(`the plugin ${plugin} has no window method ${method}`), { code: "no-method" });
    }
    const release = this.using?.(plugin);
    try {
      return await runAs(plugin, () => handler(params, { window }));
    } finally {
      release?.();
    }
  }

  publish(topic, data) {
    const message = { plugin: pluginId(this.ctx), topic, data };
    for (const listener of this.messages) listener(message);
  }

  onMessage(listener) {
    this.messages.add(listener);
    return () => this.messages.delete(listener);
  }

  add(window, url) {
    if (!WINDOW.test(window)) throw new TypeError(`${window} is not a window name`);
    const file = real(fileURLToPath(url));
    const path = this.locate(file);
    if (!path) throw new Error(`the window code at ${file} must be inside the plugin folder ${this.root}`);
    const stat = statSync(file);
    const plugin = pluginId(this.ctx);
    const source = this.sources().find((item) => item.id === plugin);
    const slots = [...(source?.slots ?? [])];
    const experimental = [...(source?.experimental ?? [])];
    const permissions = clientPermissions(source?.permissions ?? []);
    const id = `${plugin}#${++this.next}`;
    return this.ctx.effect(() => {
      this.entries.set(id, { id, plugin, window, path, version: `${stat.size}-${Math.round(stat.mtimeMs)}`, ...(slots.length ? { slots } : {}), ...(experimental.length ? { experimental } : {}), ...(permissions.length ? { permissions } : {}) });
      this.changed();
      return () => {
        this.entries.delete(id);
        this.changed();
      };
    }, "ctx.clients.add()");
  }

  locate(file) {
    for (const { prefix, dir } of this.mounts) {
      const path = within(dir, file);
      if (path) return `${prefix}/${path}`;
    }
    const path = within(this.root, file);
    if (path) return path;
    for (const { prefix, dir } of this.sources()) {
      const inner = prefix && within(dir, file);
      if (inner) return `${prefix}/${inner}`;
    }
    return null;
  }

  list(window) {
    return [...this.entries.values(), ...this.declared()].filter((entry) => !window || entry.window === window);
  }

  watch(listener) {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  changed() {
    for (const listener of this.listeners) listener(this.list());
  }
}
