import { pluginId } from "../host/clients.mjs";
import { installInjectableAccessor } from "../host/owner.mjs";
import { SOURCE } from "../host/sources.mjs";

export const PLUGIN_URI_PREFIX = "fuyu://plugin/";
export const PLUGIN_URI_OPEN = "uriOpen";
const MAX_URL_LENGTH = 2048;

const SEGMENT = /^[a-z0-9][a-z0-9._-]*$/;
const PATH = /^[a-z0-9][a-z0-9._-]*(?:\/[a-z0-9][a-z0-9._-]*)*$/;

export function parsePluginUri(url) {
  if (typeof url !== "string" || url.length > MAX_URL_LENGTH || !url.startsWith(PLUGIN_URI_PREFIX)) return null;
  let parsed;
  try {
    parsed = new URL(url);
  } catch {
    return null;
  }
  if (parsed.host !== "plugin") return null;
  const [scope, name, ...rest] = decodeURIComponent(parsed.pathname.replace(/^\/+/, "")).split("/");
  const path = rest.join("/");
  if (!SEGMENT.test(scope ?? "") || !SEGMENT.test(name ?? "") || (path !== "" && !PATH.test(path))) return null;
  return { plugin: `@${scope}/${name}`, path, query: Object.fromEntries(parsed.searchParams), url };
}

export class PluginUriRouter {
  constructor({ activation = null } = {}) {
    this.activation = activation;
    this.ctx = null;
    this.remote = null;
    this.listeners = new Map();
  }

  install(ctx) {
    this.ctx = ctx;
    const router = this;
    const unaccess = installInjectableAccessor(ctx, "uri", function () {
      const caller = this;
      return Object.freeze({
        onOpen(listener) {
          if (typeof listener !== "function") throw new TypeError("ctx.uri.onOpen requires a listener function");
          const plugin = pluginId(caller);
          return caller.effect(() => router.listen(plugin, listener), "ctx.uri.onOpen");
        },
      });
    });
    return () => void unaccess();
  }

  attach(rpc) {
    rpc.handle(PLUGIN_URI_OPEN, (params) => this.handle(params));
  }

  target(url) {
    const parsed = parsePluginUri(url);
    if (!parsed) return { status: "bad-link" };
    const entry = this.ctx?.loader ? [...this.ctx.loader.entries()].find((item) => item.options?.id === parsed.plugin) : null;
    const meta = entry?.options?.[SOURCE] ?? null;
    if (!entry || meta?.rejected?.missing) return { status: "not-installed", plugin: parsed.plugin };
    const displayName = meta?.displayName ?? null;
    if (entry.options.disabled === true) return { status: "disabled", plugin: parsed.plugin, displayName };
    if (meta?.rejected) return { status: "unavailable", plugin: parsed.plugin, displayName };
    return { status: "ok", plugin: parsed.plugin, displayName, path: parsed.path };
  }

  async handle(params) {
    const url = params?.url;
    const target = this.target(url);
    if (target.status !== "ok" || params?.check === true) return target;
    if (params?.relayed !== true) await this.activation?.forUri(target.plugin, target.path);
    const elsewhere = !this.listening(target.plugin) && Boolean(this.remote?.plugins().includes(target.plugin));
    const delivered = elsewhere ? await this.relay(target.plugin, url) : (await this.open(url)).delivered;
    return { ...target, status: delivered > 0 ? "delivered" : "not-listening", delivered };
  }

  async relay(plugin, url) {
    const answer = await this.remote.ask(plugin, PLUGIN_URI_OPEN, { url, relayed: true }).catch((error) => {
      if (error?.code === "not-ready" || error?.code === "peer-gone") return null;
      throw error;
    });
    return Number.isInteger(answer?.delivered) && answer.delivered > 0 ? answer.delivered : 0;
  }

  listen(plugin, listener) {
    const set = this.listeners.get(plugin) ?? new Set();
    set.add(listener);
    this.listeners.set(plugin, set);
    return () => {
      set.delete(listener);
      if (set.size === 0 && this.listeners.get(plugin) === set) this.listeners.delete(plugin);
    };
  }

  listening(plugin) {
    return (this.listeners.get(plugin)?.size ?? 0) > 0;
  }

  async open(url) {
    const target = parsePluginUri(url);
    if (!target) return { delivered: 0 };
    const event = Object.freeze({ path: target.path, query: Object.freeze(target.query), url: target.url });
    const listeners = [...(this.listeners.get(target.plugin) ?? [])];
    await Promise.allSettled(listeners.map(async (listener) => listener(event)));
    return { plugin: target.plugin, delivered: listeners.length };
  }
}
