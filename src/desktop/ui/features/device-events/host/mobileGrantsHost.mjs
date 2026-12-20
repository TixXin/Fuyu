import { MOBILE_GATEWAY_PLUGIN, MOBILE_SURFACE_LEVELS, messagesV1, mobileGrantsV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const EVENT = "mobileSurface.changed";
const GATEWAY_SOURCES = new Set(["market", "dev", "builtin"]);
const OUTCOMES = new Set(["succeeded", "denied", "rateLimited", "failed"]);
const BUCKETS = new Set(["continuous", "discrete"]);
const PASSED = new Set(["permission-denied", "rate-limited", "bad-params", "forbidden", "not-ready", "timeout", "peer-gone"]);
const OWNER = /^(?:builtin:[a-z0-9-]{1,32}|(?:@[A-Za-z0-9._-]+\/)?[A-Za-z0-9._-]{1,214})$/;
const MEMBER = /^[A-Za-z][A-Za-z0-9]{0,63}$/;
export const NOTICE_WINDOW_MS = 60_000;
export const NOTICE_SOURCE = "mobile-control";

const BUILTIN_TITLES = {
  "builtin:clipboard": { "zh-CN": "剪贴板", en: "Clipboard" },
  "builtin:media": { "zh-CN": "正在播放", en: "Now playing" },
  "builtin:system": { "zh-CN": "声音与屏幕", en: "Sound and screen" },
  "builtin:timers": { "zh-CN": "计时器", en: "Timers" },
  "builtin:file-shelf": { "zh-CN": "文件中转", en: "File shelf" },
  "builtin:actions": { "zh-CN": "动作", en: "Actions" },
  "builtin:calendar": { "zh-CN": "日程", en: "Calendar" },
  "builtin:desktop": { "zh-CN": "桌面视图", en: "Desktop view" },
};

const BUILTIN_ACTIONS = {
  "builtin:clipboard": { copyText: ["发到电脑剪贴板", "send to the clipboard"], pasteText: ["粘到光标处", "paste at the cursor"] },
  "builtin:media": { playPause: ["播放/暂停", "play/pause"], next: ["下一首", "next track"], previous: ["上一首", "previous track"], seek: ["拖进度", "seek"] },
  "builtin:system": {
    setVolume: ["调音量", "volume"],
    setBrightness: ["调亮度", "brightness"],
    setMuted: ["静音", "mute"],
    setAudioOutput: ["换输出设备", "audio output"],
    setKeepAwake: ["防休眠", "keep awake"],
  },
  "builtin:timers": {
    start: ["开计时器", "start a timer"],
    pause: ["暂停计时器", "pause a timer"],
    resume: ["继续计时器", "resume a timer"],
    extend: ["加时", "add time"],
    remove: ["删计时器", "remove a timer"],
    dismissRinging: ["关掉响铃", "stop the alarm"],
  },
  "builtin:actions": { run: ["运行动作", "run an action"] },
  "builtin:desktop": { windows: ["看窗口列表", "list the windows"], snapshot: ["读窗口里的界面文字", "read the text in a window"], capture: ["看窗口截图", "view a window"], act: ["点选窗口里的控件", "use a control in a window"], stop: ["急停", "emergency stop"] },
};

const NOTICE_TEXT = {
  "zh-CN": {
    title: "手机正在控制电脑",
    once: (device, owner, action) => `${device} 用「${owner}」${action}`,
    more: (device, owner, count) => `${device} 1 分钟内又用「${owner}」操作了 ${count} 次`,
  },
  en: {
    title: "A phone is controlling this computer",
    once: (device, owner, action) => `${device} used ${owner}: ${action}`,
    more: (device, owner, count) => `${device} used ${owner} ${count} more times in the last minute`,
  },
};

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const langOf = (locale) => (locale === "en" ? "en" : "zh-CN");

export function mobileGrantsError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

export function fromMobileRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  return mobileGrantsError(PASSED.has(reason) ? reason : "failed", String(error?.message ?? error), { reason });
}

function entries(ctx) {
  return ctx.loader ? [...ctx.loader.entries()] : [];
}

export function callerOf(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId ? entries(ctx).find((item) => item.options?.id === pluginId) : null;
  const meta = entry?.options?.[SOURCE] ?? null;
  const restricted = caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted";
  return {
    pluginId,
    isAppWindow: Boolean(caller?.window && !pluginId),
    isGateway: pluginId === MOBILE_GATEWAY_PLUGIN && !caller?.window && !restricted && GATEWAY_SOURCES.has(meta?.source),
  };
}

function requireGateway(ctx, caller, method) {
  if (!callerOf(ctx, caller).isGateway) {
    throw mobileGrantsError("forbidden", `mobile-grants/v1 ${method} is only for the host part of ${MOBILE_GATEWAY_PLUGIN}`);
  }
}

function requireReader(ctx, caller, method) {
  const info = callerOf(ctx, caller);
  if (!info.isGateway && !info.isAppWindow) {
    throw mobileGrantsError("forbidden", `mobile-grants/v1 ${method} is only for ${MOBILE_GATEWAY_PLUGIN} and Fuyu's own windows`);
  }
}

export function declaredSurfaces(ctx) {
  const plugins = [];
  for (const entry of entries(ctx)) {
    const meta = entry.options?.[SOURCE];
    const id = entry.options?.id;
    const surfaces = meta?.declared?.mobile;
    const untrustedManual = meta?.source === "manual" && entry.options?.trusted !== true && entry.options?.verified !== true;
    if (typeof id !== "string" || entry.options?.[TIER] === "restricted" || untrustedManual) continue;
    if (!Array.isArray(surfaces) || surfaces.length === 0) continue;
    plugins.push({
      plugin: id,
      displayName: isObject(meta.displayName) ? meta.displayName : null,
      surfaces: surfaces.map((surface) => ({
        id: surface.id,
        level: surface.level,
        methods: [...surface.methods],
        events: [...(surface.events ?? [])],
        ...(typeof surface.view === "string" && surface.view ? { view: surface.view } : {}),
        ...(typeof surface.staleAfterMs === "number" ? { staleAfterMs: surface.staleAfterMs } : {}),
      })),
    });
  }
  return plugins.sort((a, b) => a.plugin.localeCompare(b.plugin));
}

export function normalizeCallSite(params, method, { outcome = false } = {}) {
  if (!isObject(params)) throw mobileGrantsError("bad-params", `mobile-grants/v1 ${method} takes { plugin, device, level, method }`);
  const { plugin, device, level } = params;
  if (typeof plugin !== "string" || !OWNER.test(plugin)) throw mobileGrantsError("bad-params", `mobile-grants/v1 ${method} requires a plugin id or builtin:<name>`);
  if (typeof device !== "string") throw mobileGrantsError("bad-params", `mobile-grants/v1 ${method} requires the phone's name as device`);
  if (!MOBILE_SURFACE_LEVELS.includes(level)) throw mobileGrantsError("bad-params", `mobile-grants/v1 ${method} requires level ${MOBILE_SURFACE_LEVELS.join(" | ")}`);
  if (typeof params.method !== "string" || !MEMBER.test(params.method)) throw mobileGrantsError("bad-params", `mobile-grants/v1 ${method} requires a method name`);
  const site = { pluginId: plugin, device: device.slice(0, 64), level, method: params.method };
  if (outcome) {
    if (!OUTCOMES.has(params.outcome)) throw mobileGrantsError("bad-params", `mobile-grants/v1 ${method} requires outcome succeeded | denied | rateLimited | failed`);
    site.outcome = params.outcome;
  } else if (params.bucket !== undefined) {
    if (!BUCKETS.has(params.bucket)) throw mobileGrantsError("bad-params", `mobile-grants/v1 ${method} bucket must be continuous or discrete`);
    site.bucket = params.bucket;
  }
  return site;
}

export function createControlNotices({ notify, now = () => Date.now(), schedule = (fn, ms) => setTimeout(fn, ms), cancel = (timer) => clearTimeout(timer) }) {
  const windows = new Map();
  const flush = (key) => {
    const open = windows.get(key);
    windows.delete(key);
    if (open && open.extra > 0) notify({ kind: "more", device: open.device, owner: open.owner, count: open.extra });
  };
  return {
    note(device, owner, method) {
      const key = `${device}\u0000${owner}`;
      const open = windows.get(key);
      if (open && now() - open.startedAt < NOTICE_WINDOW_MS) {
        open.extra += 1;
        return "merged";
      }
      if (open) {
        cancel(open.timer);
        flush(key);
      }
      const timer = schedule(() => flush(key), NOTICE_WINDOW_MS);
      windows.set(key, { startedAt: now(), extra: 0, device, owner, timer });
      notify({ kind: "once", device, owner, method });
      return "shown";
    },
    stop() {
      for (const open of windows.values()) cancel(open.timer);
      windows.clear();
    },
  };
}

function ownerTitle(ctx, pluginId, lang) {
  const builtin = BUILTIN_TITLES[pluginId];
  if (builtin) return builtin[lang];
  const meta = entries(ctx).find((item) => item.options?.id === pluginId)?.options?.[SOURCE];
  const name = isObject(meta?.displayName) ? meta.displayName[lang] ?? meta.displayName["zh-CN"] ?? meta.displayName.en : null;
  return typeof name === "string" && name ? name : pluginId;
}

export function actionTitle(pluginId, method, lang) {
  const labels = BUILTIN_ACTIONS[pluginId]?.[method];
  return labels ? labels[lang === "en" ? 1 : 0] : method;
}

export function controlNoticeText(ctx, notice, locale) {
  const lang = langOf(locale);
  const text = NOTICE_TEXT[lang];
  const owner = ownerTitle(ctx, notice.owner, lang);
  const body = notice.kind === "once" ? text.once(notice.device, owner, actionTitle(notice.owner, notice.method, lang)) : text.more(notice.device, owner, notice.count);
  return { source: NOTICE_SOURCE, pluginId: MOBILE_GATEWAY_PLUGIN, title: text.title, body };
}

export function provideMobileGrantsService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`mobileSurface.${method}`, params).catch((error) => {
      throw fromMobileRust(error);
    });
  const logger = () => ctx.logger("mobile-grants");
  const locale = () => {
    const current = ctx.locale?.current;
    return typeof current === "function" ? current.call(ctx.locale) : current;
  };
  const notices = createControlNotices({
    notify: (notice) => {
      try {
        const sent = ctx.services.get(messagesV1).notify(controlNoticeText(ctx, notice, locale()));
        void Promise.resolve(sent).catch((error) => logger().warn(error));
      } catch (error) {
        logger().warn(error);
      }
    },
  });
  ctx.effect(() => () => notices.stop(), "mobile-grants.notices");

  const provider = ctx.services.provide(mobileGrantsV1, {
    surfaces: (_params, caller) => {
      requireReader(ctx, caller, "surfaces");
      return { plugins: declaredSurfaces(ctx) };
    },
    grants: async (_params, caller) => {
      requireReader(ctx, caller, "grants");
      return { grants: (await call("grants", null)).grants };
    },
    audit: async (_params, caller) => {
      requireReader(ctx, caller, "audit");
      return { entries: (await call("audit", null)).entries };
    },
    authorize: async (params, caller) => {
      requireGateway(ctx, caller, "authorize");
      const site = normalizeCallSite(params, "authorize");
      await call("authorize", site);
      return { allowed: true };
    },
    record: async (params, caller) => {
      requireGateway(ctx, caller, "record");
      const site = normalizeCallSite(params, "record", { outcome: true });
      await call("record", site);
      if (site.level === "control" && site.outcome === "succeeded") notices.note(site.device, site.pluginId, site.method);
      return { allowed: true };
    },
    revoke: async (params, caller) => {
      requireGateway(ctx, caller, "revoke");
      if (!isObject(params) || typeof params.plugin !== "string" || !OWNER.test(params.plugin) || !MOBILE_SURFACE_LEVELS.includes(params.level)) {
        throw mobileGrantsError("bad-params", "mobile-grants/v1 revoke takes { plugin, level }");
      }
      return { grants: (await call("revoke", { pluginId: params.plugin, level: params.level })).grants };
    },
  });
  ctx.rust.on(EVENT, (message) => {
    if (Array.isArray(message?.grants)) provider.emit("changed", { grants: message.grants });
  });
  return provider;
}
