import { noteService } from "../host/access.mjs";
import { pluginId } from "../host/clients.mjs";
import { entryOf, installInjectableAccessor } from "../host/owner.mjs";
import { serviceError } from "../host/services.mjs";
import { SOURCE } from "../host/sources.mjs";
import { layerOf } from "../host/tiers.mjs";

export const ISLAND_REQUEST_EVENT = "island.request";
export const ISLAND_WINDOW = "island";
export const ISLAND_TIMEOUT_MS = 10_000;
export const ISLAND_NOTICE_TIMEOUT_MS = 3_000;
export const ISLAND_SUMMON_METHOD = "island.pluginRequest";
export const ISLAND_SUMMON_TIMEOUT_MS = 20_000;
export const ISLAND_SUMMON_LIMIT = 3;
export const ISLAND_SUMMON_WINDOW_MS = 60_000;
const RELAY_GRACE_MS = 2_000;
export const BUILTIN_ISLAND_PAGES = Object.freeze(["todo", "calendar", "timer", "agent", "music", "search"]);
export const LEGACY_ISLAND_NOTICE_CALLERS = Object.freeze(["messages", "timer"]);
const LEGACY_NOTICE_SET = new Set(LEGACY_ISLAND_NOTICE_CALLERS);
const BUILTIN_PAGE_SET = new Set(BUILTIN_ISLAND_PAGES);
const BUILTIN_OPEN_COOLDOWN_MS = 1_000;
const ACTIONS = new Set(["open", "openBuiltin", "collapse"]);
const SUMMONING_ACTIONS = new Set(["open", "openBuiltin"]);

const NOTICE_MISSED = Object.freeze({ "not-ready": "away", "peer-gone": "away", timeout: "silent" });

const goodPage = (page) => page === undefined || page === null || (typeof page === "string" && page !== "");
const goodName = (value) => typeof value === "string" && value !== "";
const canUseLegacyNotices = (caller) => {
  const options = entryOf(caller)?.options;
  return Boolean(options?.[SOURCE]?.source === "builtin" && (options.kind === "essential" || LEGACY_NOTICE_SET.has(options.id)));
};

export class IslandControl {
  constructor({ services = null, timeoutMs = ISLAND_TIMEOUT_MS, noticeTimeoutMs = ISLAND_NOTICE_TIMEOUT_MS, summonTimeoutMs = ISLAND_SUMMON_TIMEOUT_MS } = {}) {
    this.services = services;
    this.windows = null;
    this.ctx = null;
    this.rpc = null;
    this.pending = new Map();
    this.next = 0;
    this.timeoutMs = timeoutMs;
    this.noticeTimeoutMs = noticeTimeoutMs;
    this.summonTimeoutMs = summonTimeoutMs;
    this.noticeActions = new Set();
    this.builtinOpenAt = new Map();
    this.summonedAt = new Map();
  }

  attach(rpc) {
    this.rpc = rpc;
  }

  install(ctx) {
    this.ctx = ctx;
    const control = this;
    const unaccess = installInjectableAccessor(ctx, "island", function () {
      const caller = this;
      const open = (page) => control.request("open", pluginId(caller), page).then(() => undefined);
      const openBuiltin = (page) => control.request("openBuiltin", pluginId(caller), page).then(() => undefined);
      const isListening = (service, event) => control.canInspectListener(caller, service) && control.hasListener(service, event);
      if (!canUseLegacyNotices(caller)) return Object.freeze({ open, openBuiltin, isListening });
      return Object.freeze({
        open,
        openBuiltin,
        isListening,
        notify: (notice) => control.notify(notice),
        offer: (notice) => control.offer(notice),
        onNoticeAction: (listener) => {
          const off = control.onNoticeAction(listener);
          caller.effect(() => off, "island.onNoticeAction");
          return off;
        },
      });
    });
    return () => void unaccess();
  }

  attachWindows(windows) {
    this.windows = windows;
    return () => {
      if (this.windows !== windows) return;
      this.windows = null;
      for (const id of [...this.pending.keys()]) this.finish(id, null, serviceError("peer-gone", "the island window went away before it answered"));
    };
  }

  request(action, plugin, page) {
    if (!ACTIONS.has(action)) return Promise.reject(serviceError("bad-params", `the island cannot ${action}`));
    if (!goodName(plugin)) return Promise.reject(serviceError("bad-params", "the island needs the id of the calling plugin"));
    noteService(plugin, "ctx.island", action);
    if (action === "openBuiltin") {
      if (typeof page !== "string" || !BUILTIN_PAGE_SET.has(page)) {
        return Promise.reject(serviceError("bad-params", `target must be one of ${BUILTIN_ISLAND_PAGES.join(", ")}`));
      }
      if (!this.isCoreLayerPlugin(plugin)) {
        const now = Date.now();
        const prev = this.builtinOpenAt.get(plugin) ?? 0;
        if (now - prev < BUILTIN_OPEN_COOLDOWN_MS) {
          return Promise.reject(serviceError("rate-limited", "openBuiltin can be called at most once per second"));
        }
        this.builtinOpenAt.set(plugin, now);
      }
      return this.send({ action, plugin, page }, this.timeoutMs);
    }
    if (!goodPage(page)) return Promise.reject(serviceError("bad-params", "page must be the id of one of this plugin's island pages"));
    return this.send(page ? { action, plugin, page } : { action, plugin }, this.timeoutMs);
  }

  notify(notice) {
    return this.offer(notice).then((answer) => answer.shown);
  }

  offer(notice) {
    if (!notice || typeof notice !== "object" || !goodName(notice.pluginId)) return Promise.resolve({ outcome: "answered", shown: false });
    return this.send({ action: "notify", plugin: notice.pluginId, notice }, this.noticeTimeoutMs).then(
      (shown) => ({ outcome: "answered", shown: shown === true }),
      (error) => ({ outcome: NOTICE_MISSED[error?.code] ?? "answered", shown: false }),
    );
  }

  send(payload, timeoutMs) {
    const windows = this.windows;
    if (windows?.relay) return this.ask(payload, Math.max(timeoutMs, this.summonTimeoutMs) + RELAY_GRACE_MS, (request) => windows.publish(ISLAND_REQUEST_EVENT, request));
    if (windows?.connected().includes(ISLAND_WINDOW)) {
      if (payload.action === "open") this.ctx?.clients?.recheck();
      return this.ask(payload, timeoutMs, (request) => windows.publish(ISLAND_REQUEST_EVENT, request));
    }
    if (windows && this.rpc && SUMMONING_ACTIONS.has(payload.action)) return this.summon(payload);
    return Promise.reject(serviceError("not-ready", "the island window is not connected"));
  }

  ask(payload, timeoutMs, deliver) {
    const id = ++this.next;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => this.finish(id, null, serviceError("timeout", `the island did not answer ${payload.action} within ${timeoutMs} ms`)), timeoutMs);
      timer.unref?.();
      this.pending.set(id, { resolve, reject, timer });
      deliver({ id, ...payload });
    });
  }

  summon(payload) {
    const { action, plugin } = payload;
    if (action === "open" && !this.hasIslandClient(plugin)) return Promise.reject(serviceError("no-page", `${plugin} has no island page right now`));
    if (!this.isCoreLayerPlugin(plugin)) {
      const now = Date.now();
      const recent = (this.summonedAt.get(plugin) ?? []).filter((at) => now - at < ISLAND_SUMMON_WINDOW_MS);
      if (recent.length >= ISLAND_SUMMON_LIMIT) {
        return Promise.reject(serviceError("rate-limited", `the island is closed, and ${plugin} already asked for it ${ISLAND_SUMMON_LIMIT} times in the last minute`));
      }
      this.summonedAt.set(plugin, [...recent, now]);
    }
    return this.ask(payload, this.summonTimeoutMs, (request) => {
      this.rpc.call(ISLAND_SUMMON_METHOD, request).catch((error) => this.finish(request.id, null, serviceError("not-ready", `the island could not be opened: ${error?.message ?? error}`)));
    });
  }

  isCoreLayerPlugin(plugin) {
    const entries = this.ctx?.loader?.entries?.();
    if (!entries) return false;
    for (const entry of entries) {
      if (entry?.options?.id === plugin) {
        const layer = layerOf(entry.options);
        return layer === "essential" || layer === "foundation";
      }
    }
    return false;
  }

  canInspectListener(caller, service) {
    if (typeof service !== "string" || !service) return false;
    if (entryOf(caller)?.options?.kind === "essential") return true;
    const id = pluginId(caller);
    return Boolean(id && this.services?.list?.().some((item) => item.name === service && item.plugin === id));
  }

  hasListener(service, event) {
    if (!this.windows?.connected().includes(ISLAND_WINDOW)) return false;
    const wanted = this.services?.interest?.get(`service:${service}:${event}`);
    return Boolean(wanted?.has(ISLAND_WINDOW));
  }

  hasIslandClient(plugin) {
    const clients = this.ctx?.clients;
    return Boolean(clients && [...clients.list(ISLAND_WINDOW), ...clients.dormantSlots(ISLAND_WINDOW)].some((entry) => entry.plugin === plugin));
  }

  settle(params, window) {
    if (window !== ISLAND_WINDOW) throw serviceError("bad-params", "only the island window answers island requests");
    const error = params?.error;
    return this.finish(params?.id, params?.value ?? null, error ? serviceError(typeof error.code === "string" && error.code ? error.code : "failed", String(error.message ?? "the island could not do it")) : null);
  }

  onNoticeAction(listener) {
    if (typeof listener !== "function") throw new TypeError("a notice action listener must be a function");
    const entry = (data) => listener(data);
    this.noticeActions.add(entry);
    return () => void this.noticeActions.delete(entry);
  }

  noticeAction(params, window) {
    if (window !== ISLAND_WINDOW) throw serviceError("bad-params", "only the island window reports notice actions");
    if (!goodName(params?.pluginId) || !goodName(params?.action)) throw serviceError("bad-params", "a notice action needs { pluginId, action }");
    const data = Object.freeze({ pluginId: params.pluginId, action: params.action });
    for (const listener of [...this.noticeActions]) listener(data);
    return true;
  }

  windowCall(method, params, window, plugin) {
    if (method === "island.open" || method === "island.openBuiltin" || method === "island.collapse") {
      return { value: this.request(method.slice("island.".length), plugin ?? params?.plugin, params?.page) };
    }
    if (plugin) return undefined;
    if (method === "island.result") return { value: this.settle(params, window) };
    if (method === "island.noticeAction") return { value: this.noticeAction(params, window) };
    return undefined;
  }

  finish(id, value, error) {
    const call = this.pending.get(id);
    if (!call) return false;
    this.pending.delete(id);
    clearTimeout(call.timer);
    if (error) call.reject(error);
    else call.resolve(value);
    return true;
  }
}
