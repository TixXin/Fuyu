import { AsyncLocalStorage } from "node:async_hooks";
import dc from "node:diagnostics_channel";
import { readFileSync } from "node:fs";
import { isIP } from "node:net";
import { homedir } from "node:os";
import { dirname, isAbsolute, relative, sep } from "node:path";
import { pruneStaleTempsSync, writeFileAtomicSync } from "./atomic-write.mjs";
import { uncurry } from "./primordials.mjs";

const scope = new AsyncLocalStorage();
const scopeRun = uncurry(AsyncLocalStorage.prototype.run);
const scopeExit = uncurry(AsyncLocalStorage.prototype.exit);
const scopeStore = uncurry(AsyncLocalStorage.prototype.getStore);
let active = null;
let enterHook = null;
let leaveHook = null;
let hooksLocked = false;

export function setScopeHooks(onEnter, onLeave, { lock = false } = {}) {
  if (hooksLocked) return;
  enterHook = onEnter;
  leaveHook = onLeave;
  if (lock) hooksLocked = true;
}

export function runAs(plugin, fn) {
  if (!plugin) return fn();
  enterHook?.(plugin);
  try {
    return scopeRun(scope, plugin, fn);
  } finally {
    leaveHook?.();
  }
}

export function outsidePlugins(fn) {
  enterHook?.(null);
  try {
    return scopeExit(scope, fn);
  } finally {
    leaveHook?.();
  }
}

export function currentPlugin() {
  return scopeStore(scope) ?? null;
}

export function noteHost(hostname) {
  active?.network(currentPlugin(), hostname);
}

export function noteProgram(plugin, name, detail = null) {
  active?.note(plugin, "programs", name, detail);
}

export function noteService(plugin, name, detail = null) {
  active?.service(plugin, name, detail);
}

export const ACCESS_FILE = "access.json";
export const ACCESS_KINDS = ["services", "network", "files", "programs"];
export const SAVE_AFTER_MS = 30_000;
const FORMAT = 1;
const LIMIT = 200;
const DETAIL_LIMIT = 50;
const FOLD_AFTER = 20;
const KEEP_VERSIONS = 2;
const PERMISSION_CHANNELS = {
  fs: (message) => ["files", message.resource, /write/i.test(String(message.permission)) ? "write" : "read"],
  child: (message) => ["programs", message.resource || "child process"],
  worker: () => ["programs", "worker"],
  addon: (message) => ["programs", message.resource ? `addon ${message.resource}` : "addon"],
  wasi: () => ["programs", "wasi"],
  ffi: () => ["programs", "ffi"],
  net: (message) => ["network", message.resource],
};

export function auditing(execArgv = process.execArgv, flags = process.allowedNodeEnvironmentFlags) {
  return flags.has("--permission-audit") && execArgv.some((arg) => arg === "--permission-audit" || arg === "--permission");
}

export function plainPath(path) {
  if (typeof path !== "string") return path;
  if (path.startsWith("\\\\?\\UNC\\")) return `\\\\${path.slice(8)}`;
  return path.startsWith("\\\\?\\") ? path.slice(4) : path;
}

export function inside(root, path) {
  if (!root || !path) return false;
  const rest = relative(root, path);
  return rest === "" || (!rest.startsWith("..") && !isAbsolute(rest));
}

function hostnameOf(value) {
  if (typeof value !== "string" || !value) return null;
  let host = value;
  if (value.includes("://")) {
    if (!URL.canParse(value)) return null;
    host = new URL(value).hostname;
  } else if (value.split(":").length === 2) {
    host = value.replace(/:\d+$/, "");
  }
  host = host.replace(/^\[|\]$/g, "").toLowerCase();
  return host || null;
}

function shorten(path, home) {
  return home && inside(home, path) && path !== home ? `~${sep}${relative(home, path)}` : path;
}

class Book {
  constructor(version, since) {
    this.version = version;
    this.since = since;
    this.kinds = Object.fromEntries(ACCESS_KINDS.map((kind) => [kind, new Map()]));
    this.dropped = {};
    this.perDir = new Map();
  }

  static from(data) {
    const book = new Book(String(data.version), Number(data.since) || 0);
    for (const kind of ACCESS_KINDS) {
      for (const item of Array.isArray(data.entries?.[kind]) ? data.entries[kind] : []) {
        if (typeof item?.name !== "string") continue;
        const entry = { name: item.name, first: Number(item.first) || 0, last: Number(item.last) || 0, count: Number(item.count) || 0, detail: new Set(Array.isArray(item.detail) ? item.detail.map(String) : []) };
        if (item.folded) entry.folded = true;
        book.kinds[kind].set(item.name, entry);
        if (kind === "files" && !entry.folded) book.countDir(dirname(item.name), 1);
      }
    }
    for (const [kind, count] of Object.entries(data.dropped ?? {})) if (ACCESS_KINDS.includes(kind) && Number(count) > 0) book.dropped[kind] = Number(count);
    return book;
  }

  countDir(dir, delta) {
    const next = (this.perDir.get(dir) ?? 0) + delta;
    if (next > 0) this.perDir.set(dir, next);
    else this.perDir.delete(dir);
    return next;
  }

  add(kind, name, detail, now) {
    const map = this.kinds[kind];
    if (kind === "files") return this.addFile(map, name, detail, now);
    return this.bump(map, kind, name, detail, now);
  }

  bump(map, kind, name, detail, now, extra = null) {
    let entry = map.get(name);
    if (!entry) {
      if (map.size >= LIMIT) {
        this.dropped[kind] = (this.dropped[kind] ?? 0) + 1;
        return false;
      }
      map.set(name, (entry = { name, first: now, last: now, count: 0, detail: new Set(), ...extra }));
    }
    entry.last = now;
    entry.count += 1;
    if (detail && entry.detail.size < DETAIL_LIMIT) entry.detail.add(detail);
    return true;
  }

  addFile(map, path, mode, now) {
    const dir = dirname(path);
    const folded = map.get(dir + sep);
    if (folded) return this.bump(map, "files", folded.name, mode, now);
    if (map.has(path) || this.countDir(dir, 0) < FOLD_AFTER) {
      const fresh = !map.has(path);
      const added = this.bump(map, "files", path, mode, now);
      if (added && fresh) this.countDir(dir, 1);
      return added;
    }
    const merged = { name: dir + sep, first: now, last: now, count: 0, detail: new Set(), folded: true };
    for (const [name, entry] of map) {
      if (entry.folded || dirname(name) !== dir) continue;
      merged.first = Math.min(merged.first, entry.first);
      merged.count += entry.count;
      entry.detail.forEach((item) => merged.detail.add(item));
      map.delete(name);
    }
    this.perDir.delete(dir);
    map.set(merged.name, merged);
    return this.bump(map, "files", merged.name, mode, now);
  }

  has(kind, name) {
    const map = this.kinds[kind];
    if (map.has(name)) return true;
    if (kind !== "files") return false;
    if (map.has(dirname(name) + sep)) return true;
    return name.endsWith(sep) && [...map.keys()].some((key) => key.startsWith(name));
  }

  toJSON() {
    const entries = Object.fromEntries(ACCESS_KINDS.map((kind) => [kind, [...this.kinds[kind].values()].map(({ detail, ...rest }) => ({ ...rest, detail: [...detail] }))]));
    return { version: this.version, since: this.since, entries, dropped: this.dropped };
  }
}

export class AccessRecord {
  constructor({ file = null, versionOf = () => null, ignorePath = () => false, saveAfterMs = SAVE_AFTER_MS, now = Date.now, home = homedir(), audit = auditing() } = {}) {
    this.store = file;
    this.versionOf = versionOf;
    this.ignorePath = ignorePath;
    this.saveAfterMs = saveAfterMs;
    this.now = now;
    this.home = home;
    this.audit = audit;
    this.plugins = new Map();
    this.timer = null;
    this.dirty = false;
    this.subscriptions = [];
  }

  load() {
    if (!this.store) return this;
    outsidePlugins(() => {
      pruneStaleTempsSync(this.store, { now: this.now });
    });
    let data;
    try {
      data = JSON.parse(readFileSync(this.store, "utf8"));
    } catch {
      return this;
    }
    if (data?.format !== FORMAT || !data.plugins || typeof data.plugins !== "object") return this;
    for (const [plugin, books] of Object.entries(data.plugins)) {
      if (!Array.isArray(books)) continue;
      const list = books.filter((book) => book && typeof book.version === "string").slice(0, KEEP_VERSIONS).map((book) => Book.from(book));
      if (list.length) this.plugins.set(plugin, list);
    }
    return this;
  }

  install() {
    const on = (name, listener) => {
      dc.subscribe(name, listener);
      this.subscriptions.push([name, listener]);
    };
    if (this.audit) {
      for (const [channel, read] of Object.entries(PERMISSION_CHANNELS)) {
        on(`node:permission-model:${channel}`, (message) => {
          const plugin = currentPlugin();
          if (!plugin || !message) return;
          const [kind, name, detail] = read(message);
          if (kind === "network") this.network(plugin, name);
          else if (kind === "files") this.file(plugin, name, detail);
          else this.note(plugin, kind, name);
        });
      }
    } else {
      on("undici:request:create", ({ request }) => this.network(currentPlugin(), request?.origin));
      on("http.client.request.start", ({ request }) => this.network(currentPlugin(), request?.host));
      on("net.client.socket", ({ socket }) => this.socket(currentPlugin(), socket));
    }
    active = this;
    return () => this.uninstall();
  }

  uninstall() {
    for (const [name, listener] of this.subscriptions.splice(0)) dc.unsubscribe(name, listener);
    if (active === this) active = null;
  }

  socket(plugin, socket) {
    if (!plugin || !socket?.once) return;
    let looked = false;
    socket.once("lookup", (error, _address, _family, host) => {
      looked = true;
      if (!error) this.network(plugin, host);
    });
    socket.once("connect", () => {
      if (!looked && socket.remoteAddress) this.network(plugin, socket.remoteAddress);
    });
  }

  service(plugin, name, member) {
    if (plugin && plugin !== "host") this.note(plugin, "services", name, member);
  }

  network(plugin, value) {
    const host = hostnameOf(value);
    if (plugin && host) this.note(plugin, "network", host);
  }

  file(plugin, raw, mode) {
    const path = plainPath(raw);
    if (!plugin || typeof path !== "string" || !path || this.ignorePath(plugin, path)) return;
    this.note(plugin, "files", shorten(path, this.home), mode);
  }

  note(plugin, kind, name, detail = null) {
    if (!plugin || !name) return;
    const version = this.versionOf(plugin);
    if (!version) return;
    let list = this.plugins.get(plugin);
    if (!list) this.plugins.set(plugin, (list = []));
    const now = this.now();
    if (list[0]?.version !== version) {
      list.unshift(new Book(version, now));
      list.length = Math.min(list.length, KEEP_VERSIONS);
    }
    if (list[0].add(kind, String(name), detail, now)) this.touch();
  }

  touch() {
    this.dirty = true;
    if (this.timer || !this.store) return;
    outsidePlugins(() => {
      this.timer = setTimeout(() => {
        this.timer = null;
        this.save();
      }, this.saveAfterMs);
      this.timer.unref?.();
    });
  }

  save() {
    if (!this.dirty || !this.store) return;
    clearTimeout(this.timer);
    this.timer = null;
    const data = { format: FORMAT, plugins: Object.fromEntries([...this.plugins].map(([plugin, books]) => [plugin, books.map((book) => book.toJSON())])) };
    outsidePlugins(() => {
      writeFileAtomicSync(this.store, JSON.stringify(data));
    });
    this.dirty = false;
  }

  forget(plugin) {
    if (this.plugins.delete(plugin)) this.touch();
  }

  summary(plugin, { declaredHost = null } = {}) {
    const [current, previous] = this.plugins.get(plugin) ?? [];
    const recording = { services: true, network: true, files: this.audit, programs: this.audit };
    if (current?.kinds.programs.size) recording.programs = true;
    if (!current) return { plugin, version: null, since: null, previousVersion: null, recording, kinds: Object.fromEntries(ACCESS_KINDS.map((kind) => [kind, []])), dropped: {} };
    const kinds = {};
    for (const kind of ACCESS_KINDS) {
      kinds[kind] = [...current.kinds[kind].values()]
        .sort((a, b) => b.last - a.last || a.name.localeCompare(b.name))
        .map(({ detail, ...entry }) => {
          const item = { ...entry, detail: [...detail].sort(), fresh: Boolean(previous) && !previous.has(kind, entry.name) };
          if (kind === "network") {
            if (isIP(entry.name)) item.ip = true;
            if (declaredHost && !item.ip) item.undeclared = !declaredHost(entry.name);
          }
          return item;
        });
    }
    return { plugin, version: current.version, since: current.since, previousVersion: previous?.version ?? null, recording, kinds, dropped: { ...current.dropped } };
  }
}
