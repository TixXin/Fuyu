import { defineService } from "../services.mjs";
import { serviceError } from "../host/services.mjs";
import { SOURCE } from "../host/sources.mjs";

export const SOUND_SERVICE_NAME = "sound/v1";
export const SOUND_EVENTS = Object.freeze([
  "start",
  "complete",
  "error",
  "approval",
  "question",
  "ack",
  "compact",
  "idle",
  "quotaLow",
  "quotaReset",
  "notify",
  "warning",
]);
export const SOUND_MIN_INTERVAL_MS = 300;
const ISLAND_WINDOW = "island";
const PLUGIN_PACK_PREFIX = "plugin:";

const BUILTIN_SOUND_PACK = Object.freeze({
  id: "thumb-piano",
  name: Object.freeze({ "zh-CN": "拇指琴（内置）", en: "Thumb Piano (Built-in)" }),
  plugin: null,
  builtin: true,
  events: Object.freeze([...SOUND_EVENTS]),
});

const soundDef = defineService(SOUND_SERVICE_NAME, {
  methods: {
    play: true,
    packs: true,
    events: true,
    setPolicy: true,
    reportPacks: true,
  },
  events: {
    changed: true,
    playRequested: true,
  },
});

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function isIslandWindow(caller) {
  return caller?.window === ISLAND_WINDOW && caller.plugin === undefined;
}

function normalizePackSummary(pack) {
  if (!isObject(pack) || typeof pack.id !== "string" || pack.id.trim() === "") return null;
  const events = Array.isArray(pack.events) ? pack.events.filter((event) => SOUND_EVENTS.includes(event)) : [];
  if (events.length === 0) return null;
  const name = typeof pack.name === "string" || isObject(pack.name) ? pack.name : pack.id;
  return {
    id: pack.id.trim(),
    name,
    ...(typeof pack.description === "string" || isObject(pack.description) ? { description: pack.description } : {}),
    plugin: typeof pack.plugin === "string" && pack.plugin ? pack.plugin : null,
    builtin: Boolean(pack.builtin),
    events: [...new Set(events)],
  };
}

export class PluginSound {
  constructor({ services, now = Date.now, minIntervalMs = SOUND_MIN_INTERVAL_MS } = {}) {
    this.services = services;
    this.now = now;
    this.minIntervalMs = minIntervalMs;
    this.ctx = null;
    this.handle = null;
    this.rpc = null;
    this.policy = { muted: false, quietHours: false };
    this.localPacks = [];
    this.lastPlayedByCaller = new Map();
    this.lastPacksKey = "";
  }

  attach(rpc) {
    this.rpc = rpc;
    rpc.handle("sounds.packsChanged", () => {
      void this.refreshLocalPacks();
    });
    void this.refreshLocalPacks();
  }

  async refreshLocalPacks() {
    if (!this.rpc) return;
    try {
      const listed = await this.rpc.call("sounds.packs", {});
      if (!Array.isArray(listed)) return;
      this.localPacks = listed
        .map((pack) =>
          normalizePackSummary({
            id: pack?.id,
            name: pack?.nameEn ? { "zh-CN": pack.name, en: pack.nameEn } : pack?.name,
            plugin: null,
            builtin: false,
            events: pack?.events,
          }),
        )
        .filter(Boolean);
      this.syncPacks();
    } catch {
      return;
    }
  }

  install(ctx) {
    this.ctx = ctx;
    this.handle = this.services.provideBuiltin(ctx, soundDef, {
      play: (params, caller) => this.play(params, caller),
      packs: () => this.packs(),
      events: () => this.events(),
      setPolicy: (params, caller) => this.setPolicy(params, caller),
      reportPacks: (params, caller) => this.reportPacks(params, caller),
    });
    this.lastPacksKey = JSON.stringify(this.packs());
    const sync = () => this.syncPacks();
    const offStatus = ctx.on("internal/status", sync);
    const offPartial = ctx.on("loader/partial-dispose", sync);
    const offDispose = ctx.effect(() => () => {
      this.lastPlayedByCaller.clear();
    }, "sound.service");
    return () => {
      offStatus();
      offPartial();
      void offDispose();
      void this.handle?.dispose();
    };
  }

  events() {
    return [...SOUND_EVENTS];
  }

  pluginPacks() {
    const entries = this.ctx?.loader?.entries?.();
    if (!entries) return [];
    const list = [];
    for (const entry of entries) {
      if (entry?.options?.disabled === true) continue;
      const meta = entry?.options?.[SOURCE];
      const packs = meta?.declared?.soundPacks;
      const pluginId = meta?.package ?? entry?.options?.id ?? null;
      if (!pluginId || !Array.isArray(packs)) continue;
      for (const pack of packs) {
        if (!isObject(pack) || typeof pack.id !== "string" || !isObject(pack.events)) continue;
        const events = Object.keys(pack.events).filter((event) => SOUND_EVENTS.includes(event));
        if (events.length === 0) continue;
        list.push({
          id: `${PLUGIN_PACK_PREFIX}${pluginId}:${pack.id}`,
          name: pack.name,
          ...(pack.description !== undefined ? { description: pack.description } : {}),
          plugin: pluginId,
          builtin: false,
          events,
        });
      }
    }
    return list;
  }

  packs() {
    const out = [BUILTIN_SOUND_PACK];
    const seen = new Set([BUILTIN_SOUND_PACK.id]);
    for (const pack of [...this.localPacks, ...this.pluginPacks()]) {
      if (seen.has(pack.id)) continue;
      seen.add(pack.id);
      out.push(pack);
    }
    return out;
  }

  syncPacks() {
    const current = this.packs();
    const key = JSON.stringify(current);
    if (key === this.lastPacksKey) return;
    this.lastPacksKey = key;
    this.handle?.emit("changed", { packs: current });
  }

  setPolicy(params, caller) {
    if (!isIslandWindow(caller)) {
      throw serviceError("forbidden", "sound/v1 setPolicy only answers Fuyu's island window", { service: SOUND_SERVICE_NAME });
    }
    if (!isObject(params)) {
      throw serviceError("bad-params", "sound/v1 setPolicy expects an object", { service: SOUND_SERVICE_NAME });
    }
    if (params.muted !== undefined) this.policy.muted = Boolean(params.muted);
    if (params.quietHours !== undefined) this.policy.quietHours = Boolean(params.quietHours);
    return { ...this.policy };
  }

  reportPacks(params, caller) {
    if (!isIslandWindow(caller)) {
      throw serviceError("forbidden", "sound/v1 reportPacks only answers Fuyu's island window", { service: SOUND_SERVICE_NAME });
    }
    const list = Array.isArray(params?.packs) ? params.packs.map(normalizePackSummary).filter(Boolean) : null;
    if (list === null) {
      throw serviceError("bad-params", "sound/v1 reportPacks expects { packs: [...] }", { service: SOUND_SERVICE_NAME });
    }
    this.localPacks = list;
    this.syncPacks();
    return this.packs();
  }

  async play(params, caller) {
    if (!isObject(params)) {
      throw serviceError("bad-params", "sound/v1 play expects an object with event", { service: SOUND_SERVICE_NAME });
    }
    const event = params.event;
    if (typeof event !== "string" || !SOUND_EVENTS.includes(event)) {
      throw serviceError("bad-params", `sound/v1 play requires a known event (${SOUND_EVENTS.join(", ")})`, { service: SOUND_SERVICE_NAME });
    }
    let pack = null;
    if (params.pack !== undefined && params.pack !== null) {
      if (typeof params.pack !== "string" || params.pack.trim() === "" || params.pack.length > 128) {
        throw serviceError("bad-params", "sound/v1 play pack must be a non-empty string up to 128 characters", { service: SOUND_SERVICE_NAME });
      }
      pack = params.pack.trim();
    }
    let volume = null;
    if (params.volume !== undefined && params.volume !== null) {
      if (typeof params.volume !== "number" || !Number.isFinite(params.volume) || params.volume < 0 || params.volume > 1) {
        throw serviceError("bad-params", "sound/v1 play volume must be a number between 0 and 1", { service: SOUND_SERVICE_NAME });
      }
      volume = params.volume;
    }
    if (this.policy.muted) return { played: false, reason: "muted" };
    if (this.policy.quietHours) return { played: false, reason: "quiet-hours" };
    const key = typeof caller?.plugin === "string" && caller.plugin
      ? `plugin:${caller.plugin}`
      : typeof caller?.window === "string" && caller.window
        ? `window:${caller.window}`
        : "host";
    const at = this.now();
    const last = this.lastPlayedByCaller.get(key) ?? -Infinity;
    if (at - last < this.minIntervalMs) {
      return { played: false, reason: "throttled" };
    }
    this.lastPlayedByCaller.set(key, at);
    if (this.rpc) {
      try {
        const result = await this.rpc.call("sounds.play", {
          name: event,
          ...(pack !== null ? { pack } : {}),
          ...(volume !== null ? { volume } : {}),
        });
        if (!result?.played) {
          return { played: false, reason: typeof result?.reason === "string" ? result.reason : "quiet-hours" };
        }
      } catch {
        return { played: false, reason: "failed" };
      }
    }
    this.handle?.emit("playRequested", {
      event,
      pack,
      volume,
      plugin: typeof caller?.plugin === "string" ? caller.plugin : null,
      at,
    });
    return { played: true };
  }
}
