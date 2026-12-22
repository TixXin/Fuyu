import { isObject } from "./extensionsHelpers.mjs";
import { serviceError } from "../host/services.mjs";

const BUILTIN_TRANSLATOR_ENGINES = new Set(["deepseek", "volcengine", "dashscope", "moonshot", "siliconflow", "openai", "custom"]);
const LOWER_ID_RE = /^[a-z][a-z0-9._-]{0,62}$/;
const PROVIDER_ID_RE = /^[a-zA-Z][a-zA-Z0-9._-]{0,62}$/;
const CONTROL_PROVIDER_RE = /^(\*|[a-zA-Z][a-zA-Z0-9._-]{0,62})$/;
const ADAPTER_ID_RE = /^[a-zA-Z0-9][a-zA-Z0-9._:@/-]{0,127}$/;
const EFFORT_RE = /^[a-zA-Z0-9][a-zA-Z0-9_-]{0,31}$/;
const SCREENSHOT_ICONS = new Set(["inbox", "bot", "sparkles", "share", "copy", "pin", "wand", "notebook", "list-todo"]);
const SEARCH_ICONS = new Set([
  "app-window", "file", "folder", "terminal", "calculator", "clipboard", "list-todo", "notebook",
  "globe", "search", "zap", "star", "settings", "music", "calendar", "wand", "store",
]);
const SEARCH_KEYWORD_RE = /^[a-z0-9]{1,12}$/;
const CLIPBOARD_GROUPS = new Set(["paste", "entry", "record"]);
const CLIPBOARD_SURFACES = new Set(["clipboard", "selection"]);
const CLIPBOARD_KINDS = new Set(["text", "image", "files"]);

const clamp = (v, lo, hi, fb) => (typeof v === "number" && Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : fb);
const trimMax = (v, max) => (typeof v === "string" ? v.trim().slice(0, max) : "");

function zhCnEnLabel(label, field) {
  if (!isObject(label) || !trimMax(label["zh-CN"], 120) || !trimMax(label.en, 120)) {
    throw serviceError("bad-params", `${field} must be { "zh-CN", en } with non-empty text`);
  }
  return { "zh-CN": label["zh-CN"].trim(), en: label.en.trim() };
}

function searchIconOf(value) {
  if (typeof value !== "string") return null;
  const icon = value.trim();
  if (SEARCH_ICONS.has(icon) || /^emoji:.{1,8}$/u.test(icon) || /^text:.{1,3}$/u.test(icon)) return icon;
  return null;
}

export function toSearchSpec(spec, plugin, rev = 0) {
  if (!isObject(spec)) throw serviceError("bad-params", "searchSources.register needs a source object");
  const id = trimMax(spec.id, 120);
  if (!id) throw serviceError("bad-params", "a search source needs a non-empty string id");
  if (!isObject(spec.label) || !trimMax(spec.label["zh-CN"], 40) || !trimMax(spec.label.en, 40)) {
    throw serviceError("bad-params", `search source ${id} needs label { "zh-CN", en }`);
  }
  const items = typeof spec.items === "function" ? spec.items : null;
  const search = typeof spec.search === "function" ? spec.search : null;
  if (!items && !search) throw serviceError("bad-params", `search source ${id} needs items() or search()`);
  if (spec.run !== undefined && typeof spec.run !== "function") throw serviceError("bad-params", `search source ${id}: run must be a function`);
  const run = typeof spec.run === "function" ? spec.run : null;
  const kwRaw = typeof spec.keyword === "string" ? spec.keyword.trim().toLowerCase() : "";
  const order = clamp(spec.order, -1000, 1000, 100);
  const minLength = Math.round(clamp(spec.minLength, 1, 50, 1));
  const timeoutMs = Math.round(clamp(spec.timeoutMs, 50, 3000, 800));
  const cacheMs = Math.round(clamp(spec.cacheMs, 0, 60_000, 60_000));
  return {
    id,
    order,
    data: {
      id,
      label: { "zh-CN": trimMax(spec.label["zh-CN"], 40), en: trimMax(spec.label.en, 40) },
      icon: searchIconOf(spec.icon),
      keyword: SEARCH_KEYWORD_RE.test(kwRaw) ? kwRaw : null,
      order,
      minLength,
      timeoutMs,
      cacheMs,
      hasItems: Boolean(items),
      hasSearch: Boolean(search),
      hasRun: Boolean(run),
      owner: plugin || null,
      rev,
    },
    handler: async (payload) => {
      if (payload?.op === "items") return items ? await items({ locale: payload.locale }) : [];
      if (payload?.op === "search") return search ? await search({ text: payload.text, locale: payload.locale, ...(typeof payload.id === "string" ? { id: payload.id } : {}) }, { limit: payload.limit }) : [];
      if (payload?.op === "run") return run ? await run(payload.raw, { locale: payload.locale, text: payload.text }) : null;
      if (search) return await search({ text: payload?.text ?? "", locale: payload?.locale ?? "zh-CN" }, { limit: payload?.limit ?? 20 });
      return items ? await items({ locale: payload?.locale ?? "zh-CN" }) : [];
    },
  };
}

export function toTranslatorSpec(spec) {
  if (!isObject(spec) || typeof spec.engine !== "string" || !LOWER_ID_RE.test(spec.engine)) {
    throw serviceError("bad-params", "a translation engine needs an id matching /^[a-z][a-z0-9._-]{0,62}$/");
  }
  if (BUILTIN_TRANSLATOR_ENGINES.has(spec.engine)) throw serviceError("conflict", `translation engine ${spec.engine} is already registered`, { engine: spec.engine });
  if (typeof spec.translate !== "function") throw serviceError("bad-params", `translation engine ${spec.engine} must provide a translate function`);
  if (spec.rewrite !== undefined && typeof spec.rewrite !== "function") throw serviceError("bad-params", `translation engine ${spec.engine}: rewrite must be a function when given`);
  const label = spec.label === undefined ? undefined : zhCnEnLabel(spec.label, "a translation engine label");
  const defaultModel = typeof spec.defaultModel === "string" && spec.defaultModel.trim() ? spec.defaultModel.trim() : undefined;
  const hasSecret = spec.hasSecret === undefined ? true : spec.hasSecret;
  const dynamicSecret = typeof hasSecret === "function";
  const norm = (res) => {
    const text = typeof res === "string" ? res : isObject(res) && typeof res.text === "string" ? res.text : null;
    if (text === null) throw serviceError("bad-result", `translation engine ${spec.engine} must return { text } or a string`);
    return { text, engine: spec.engine };
  };
  return {
    id: spec.engine,
    order: 0,
    data: {
      engine: spec.engine,
      ...(label ? { label } : {}),
      ...(defaultModel ? { defaultModel } : {}),
      hasSecret: dynamicSecret ? true : hasSecret !== false,
      dynamicSecret,
      supportsRewrite: Boolean(spec.rewrite),
    },
    handler: async (payload) => {
      if (payload?.op === "hasSecret") return dynamicSecret ? Boolean(await hasSecret()) : hasSecret !== false;
      const text = typeof payload?.text === "string" ? payload.text.trim() : "";
      if (!text) throw serviceError("empty-text", `translator/v1 ${payload?.op === "rewrite" ? "rewrite" : "translate"} needs non-empty text`, { reason: "translation.empty" });
      const model = typeof payload?.model === "string" && payload.model.trim() ? payload.model.trim() : defaultModel ?? null;
      if (payload?.op === "rewrite") {
        if (!spec.rewrite) throw serviceError("unsupported", `translation engine ${spec.engine} does not support rewrite`);
        return norm(await spec.rewrite({ text, task: payload?.task ?? "polish", prompt: payload?.prompt ?? null, model }, { progress: () => {} }));
      }
      return norm(await spec.translate({ text, direction: payload?.direction ?? "auto", model }));
    },
  };
}

export function toScreenshotSpec(spec) {
  if (!isObject(spec) || typeof spec.id !== "string" || !LOWER_ID_RE.test(spec.id)) {
    throw serviceError("bad-params", "a screenshot action needs an id matching /^[a-z][a-z0-9._-]{0,62}$/");
  }
  if (typeof spec.run !== "function") throw serviceError("bad-params", `screenshot action ${spec.id} must provide a run function`);
  const normLabel = (v, f) => (typeof v === "string" && v.trim() ? { "zh-CN": v.trim(), en: v.trim() } : zhCnEnLabel(v, f));
  const label = normLabel(spec.label, `screenshot action ${spec.id} label`);
  const disabledTitle = spec.disabledTitle === undefined ? undefined : normLabel(spec.disabledTitle, `screenshot action ${spec.id} disabledTitle`);
  const icon = typeof spec.icon === "string" && SCREENSHOT_ICONS.has(spec.icon) ? spec.icon : "sparkles";
  const order = typeof spec.order === "number" && Number.isFinite(spec.order) ? spec.order : 100;
  return {
    id: spec.id,
    order,
    data: {
      id: spec.id,
      label,
      ...(disabledTitle ? { disabledTitle } : {}),
      icon,
      order,
      disabled: typeof spec.disabled === "function" ? Boolean(spec.disabled()) : spec.disabled === true,
      keeps: spec.keeps === true,
      ...(spec.readsText === true ? { readsText: true } : {}),
    },
    handler: async (context) => {
      if (!isObject(context) || typeof context.path !== "string" || !context.path.trim()) {
        throw serviceError("bad-params", `screenshot action ${spec.id} needs { path }`);
      }
      const src = isObject(context.source) && typeof context.source.app === "string" && context.source.app.trim()
        ? {
            app: context.source.app.trim(),
            title: typeof context.source.title === "string" && context.source.title.trim() ? context.source.title.trim() : null,
            url: typeof context.source.url === "string" && context.source.url.trim() ? context.source.url.trim() : null,
          }
        : null;
      const res = await spec.run({
        path: context.path,
        saved: context.saved === true,
        thumbnail: typeof context.thumbnail === "string" ? context.thumbnail : null,
        text: typeof context.text === "string" ? context.text : null,
        source: src,
        locale: context.locale === "en" ? "en" : "zh-CN",
      });
      if (typeof res === "string" && res.trim()) return { message: res.trim(), dismiss: false };
      if (isObject(res)) return { message: typeof res.message === "string" && res.message.trim() ? res.message.trim() : null, dismiss: res.dismiss === true };
      return { message: null, dismiss: false };
    },
  };
}

export function toLyricsSpec(spec) {
  if (!isObject(spec) || typeof spec.id !== "string" || !spec.id.trim()) throw serviceError("bad-params", "lyricsSources.register needs a non-empty string id");
  if (typeof spec.lookup !== "function") throw serviceError("bad-params", `lyrics source ${spec.id} needs a lookup(query) function`);
  const id = spec.id.trim();
  const order = typeof spec.order === "number" && Number.isFinite(spec.order) ? spec.order : 100;
  return {
    id,
    order,
    data: { id, ...(isObject(spec.label) || typeof spec.label === "string" ? { label: spec.label } : {}), order, beforeBuiltin: spec.beforeBuiltin === true || order < 50 },
    handler: (query) => spec.lookup(query),
  };
}

export function toCalendarSpec(spec) {
  if (!isObject(spec) || typeof spec.id !== "string" || !LOWER_ID_RE.test(spec.id)) throw serviceError("bad-params", "a calendar source needs an id matching /^[a-z][a-z0-9._-]{0,62}$/");
  if (typeof spec.name !== "string" || !spec.name.trim()) throw serviceError("bad-params", `calendar source ${spec.id} needs a non-empty name`);
  if (typeof spec.events !== "function") throw serviceError("bad-params", `calendar source ${spec.id} must provide an events function`);
  const kind = typeof spec.kind === "string" && spec.kind.trim() ? spec.kind.trim() : "plugin";
  const host = typeof spec.host === "string" && spec.host.trim() ? spec.host.trim() : spec.id;
  return { id: spec.id, order: 0, data: { id: spec.id, kind, name: spec.name.trim(), host }, handler: (params) => spec.events(params) };
}

export function toAgentSourceSpec(spec) {
  if (!isObject(spec) || typeof spec.provider !== "string" || !PROVIDER_ID_RE.test(spec.provider)) {
    throw serviceError("bad-params", "an agent source needs a provider matching /^[a-zA-Z][a-zA-Z0-9._-]{0,62}$/");
  }
  for (const fn of ["sessions", "others", "focus", "usage"]) {
    if (spec[fn] !== undefined && typeof spec[fn] !== "function") throw serviceError("bad-params", `agent source ${spec.provider}: ${fn} must be a function when given`);
  }
  return {
    id: spec.provider,
    order: 0,
    data: { provider: spec.provider, hasSessions: Boolean(spec.sessions), hasOthers: Boolean(spec.others), hasFocus: Boolean(spec.focus), hasUsage: Boolean(spec.usage) },
    handler: async (payload) => {
      if (payload?.op === "sessions") return spec.sessions ? await spec.sessions() : [];
      if (payload?.op === "others") return spec.others ? await spec.others() : [];
      if (payload?.op === "focus") return spec.focus ? await spec.focus(payload.params) : null;
      if (payload?.op === "usage") return spec.usage ? await spec.usage() : null;
      const [sessions, others] = await Promise.all([spec.sessions ? spec.sessions() : [], spec.others ? spec.others() : []]);
      return { sessions, others };
    },
  };
}

let controlSeq = 0;
export function toAgentControlSpec(spec) {
  if (!isObject(spec) || typeof spec.provider !== "string" || !CONTROL_PROVIDER_RE.test(spec.provider)) {
    throw serviceError("bad-params", 'a control adapter needs a provider matching /^(\\*|[a-zA-Z][a-zA-Z0-9._-]{0,62})$/');
  }
  if (typeof spec.sendPrompt !== "function") throw serviceError("bad-params", `control adapter for ${spec.provider} requires a sendPrompt function`);
  if (spec.match !== undefined && typeof spec.match !== "function") throw serviceError("bad-params", `control adapter for ${spec.provider}: match must be a function when given`);
  if (spec.switchEffort !== undefined && typeof spec.switchEffort !== "function") throw serviceError("bad-params", `control adapter for ${spec.provider}: switchEffort must be a function when given`);
  const priority = spec.priority === undefined ? 0 : spec.priority;
  if (typeof priority !== "number" || !Number.isFinite(priority)) throw serviceError("bad-params", `control adapter for ${spec.provider}: priority must be a finite number`);
  const id = spec.id === undefined ? `${spec.provider}:${++controlSeq}` : String(spec.id);
  if (!ADAPTER_ID_RE.test(id)) throw serviceError("bad-params", `control adapter id "${id}" contains invalid characters`);
  const efforts = Array.isArray(spec.effortOptions) ? spec.effortOptions.filter((e) => typeof e === "string" && EFFORT_RE.test(e.trim())).map((e) => e.trim()) : [];
  return {
    id,
    order: -priority,
    data: {
      id,
      provider: spec.provider,
      priority,
      hasMatch: Boolean(spec.match),
      hasSwitchEffort: Boolean(spec.switchEffort),
      ...(efforts.length ? { effortOptions: efforts } : {}),
      needsUnlock: spec.needsUnlock !== false,
    },
    handler: async (payload) => {
      if (payload?.op === "match") return spec.match ? await spec.match(payload.session) : true;
      if (payload?.op === "switchEffort") return spec.switchEffort ? await spec.switchEffort(payload.params) : false;
      return spec.sendPrompt(payload?.params ?? payload);
    },
  };
}

export function toClipboardActionSpec(spec) {
  if (!isObject(spec) || typeof spec.id !== "string" || !spec.id.trim()) throw serviceError("bad-params", "clipboardActions.register needs a non-empty string id");
  if (typeof spec.run !== "function") throw serviceError("bad-params", `clipboard action ${spec.id} needs a run(context) function`);
  if (!isObject(spec.label) || typeof spec.label.zh !== "string" || typeof spec.label.en !== "string") {
    throw serviceError("bad-params", `clipboard action ${spec.id} needs a static { zh, en } label across worker threads`);
  }
  if (spec.match !== undefined) throw serviceError("bad-params", `clipboard action ${spec.id} cannot use synchronous match() across worker threads`);
  if (spec.surfaces !== undefined && (!Array.isArray(spec.surfaces) || spec.surfaces.length === 0 || !spec.surfaces.every((s) => CLIPBOARD_SURFACES.has(s)))) {
    throw serviceError("bad-params", `clipboard action ${spec.id} surfaces must list "clipboard" and/or "selection"`);
  }
  if (spec.kinds !== undefined && (!Array.isArray(spec.kinds) || spec.kinds.length === 0 || !spec.kinds.every((k) => CLIPBOARD_KINDS.has(k)))) {
    throw serviceError("bad-params", `clipboard action ${spec.id} kinds must list "text", "image" and/or "files"`);
  }
  const id = spec.id.trim();
  const order = typeof spec.order === "number" && Number.isFinite(spec.order) ? spec.order : 100;
  return {
    id,
    order,
    data: {
      id,
      label: { zh: spec.label.zh, en: spec.label.en },
      ...(isObject(spec.note) || typeof spec.note === "string" ? { note: spec.note } : {}),
      icon: typeof spec.icon === "string" && spec.icon.trim() ? spec.icon.trim() : "wand",
      group: CLIPBOARD_GROUPS.has(spec.group) ? spec.group : "entry",
      keywords: Array.isArray(spec.keywords) ? spec.keywords.filter((w) => typeof w === "string" && w.trim()) : [],
      order,
      surfaces: spec.surfaces === undefined ? ["clipboard"] : [...new Set(spec.surfaces)],
      kinds: spec.kinds === undefined ? ["text"] : [...new Set(spec.kinds)],
    },
    handler: (context) => spec.run(context),
  };
}

let msgSeq = 0;
export function toMessageSourceSpec(spec) {
  if (!isObject(spec) || typeof spec.id !== "string" || !spec.id.trim()) throw serviceError("bad-params", "messageSources.register needs a non-empty string id");
  const okLabel = typeof spec.label === "string" || (isObject(spec.label) && typeof spec.label.zh === "string" && typeof spec.label.en === "string");
  if (!okLabel) throw serviceError("bad-params", `message source ${spec.id} needs a label (string or { zh, en })`);
  const id = spec.id.trim();
  const order = typeof spec.order === "number" && Number.isFinite(spec.order) ? spec.order : 100;
  return {
    id,
    order,
    data: {
      id,
      label: spec.label,
      builtin: spec.builtin === true,
      ...(typeof spec.pluginId === "string" && spec.pluginId.trim() ? { pluginId: spec.pluginId.trim() } : {}),
      enabled: spec.enabled !== false,
      order,
      hasClear: typeof spec.clear === "function",
      registeredSeq: ++msgSeq,
    },
    handler: async (payload) => {
      if (payload?.op === "clear") return spec.clear ? await spec.clear() : undefined;
      if (payload?.op === "open") return spec.open ? await spec.open(payload.params) : undefined;
      return spec.status ? await spec.status() : null;
    },
  };
}

export const SEAM_TABLE = Object.freeze([
  { seam: "search.sources", point: "search.sources/v1", accessor: "searchSources", build: toSearchSpec, search: true },
  { seam: "translator.engines", point: "translator.engines/v1", accessor: "translatorEngines", build: toTranslatorSpec },
  { seam: "screenshot.actions", point: "screenshot.actions/v1", accessor: "screenshotActions", build: toScreenshotSpec },
  { seam: "lyrics.sources", point: "lyrics.sources/v1", accessor: "lyricsSources", build: toLyricsSpec },
  { seam: "calendar.sources", point: "calendar.sources/v1", accessor: "calendarSources", build: toCalendarSpec },
  { seam: "agents.sources", point: "agents.sources/v1", accessor: "agentSources", build: toAgentSourceSpec },
  { seam: "agents.controls", point: "agents.controls/v1", accessor: "agentControls", build: toAgentControlSpec, aliases: ["registerAdapter"] },
  { seam: "clipboard.actions", point: "clipboard.actions/v1", accessor: "clipboardActions", build: toClipboardActionSpec },
  { seam: "messages.sources", point: "messages.sources/v1", accessor: "messageSources", build: toMessageSourceSpec },
]);
