import { CONTRIBUTION_ID, SERVICE_NAME, isJsonValue, validateExtensionSchema, validateExtensionValue } from "@fuyu/plugin-manifest";
import { ownsService } from "@fuyu/plugin-manifest/names";
import { defineService } from "../services.mjs";
import { pluginId } from "../host/clients.mjs";
import { setOwn } from "../host/object-keys.mjs";
import { entryOf } from "../host/owner.mjs";
import { serviceError } from "../host/services.mjs";
import { SOURCE } from "../host/sources.mjs";
import { INTERNAL } from "../host/status.mjs";
import { BUILTIN_SEAM_SERVICES, servicesForPoint } from "./builtinSeam.mjs";

export { BUILTIN_SEAM_SERVICES, servicesForPoint };

export const EXTENSIONS_BRIDGE_NAME = "extensions.bridge/v1";
export const REMOTE_CALLBACK_PREFIX = "__fuyu_ext__:";
const ENVELOPE_KEYS = new Set(["id", "command", "order", "data"]);

export const EXTENSIONS_BRIDGE_DEF = defineService(EXTENSIONS_BRIDGE_NAME, {
  methods: { contribute: true, withdraw: true, list: true, define: true, undefine: true, invoke: true },
  events: { changed: true, handoff: true },
});

export const BUILTIN_SEAM_POINTS = Object.freeze({
  "translator.engines": "translator.engines/v1",
  "lyrics.sources": "lyrics.sources/v1",
  "calendar.sources": "calendar.sources/v1",
  "agents.sources": "agents.sources/v1",
  "agents.controls": "agents.controls/v1",
  "clipboard.actions": "clipboard.actions/v1",
  "screenshot.actions": "screenshot.actions/v1",
  "messages.sources": "messages.sources/v1",
  "search.sources": "search.sources/v1",
});

export function activeBuiltinSeamsFrom(definitions) {
  const active = [];
  for (const [seam, point] of Object.entries(BUILTIN_SEAM_POINTS)) {
    const def = definitions?.get?.(point);
    if (def && !def.disposed) active.push(seam);
  }
  return active;
}

export function sanitizeRemotePayload(value) {
  if (value === null || typeof value === "string" || typeof value === "boolean") return value;
  if (typeof value === "number") return Number.isFinite(value) ? value : null;
  if (value === undefined || typeof value === "function" || typeof value === "symbol" || typeof value === "bigint") return undefined;
  if (Array.isArray(value)) return value.map((item) => sanitizeRemotePayload(item) ?? null);
  const proto = Object.getPrototypeOf(value);
  if (proto !== Object.prototype && proto !== null) return undefined;
  const out = {};
  for (const [k, v] of Object.entries(value)) {
    const clean = sanitizeRemotePayload(v);
    if (clean !== undefined) setOwn(out, k, clean);
  }
  return out;
}

export const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

export function cloneData(value) {
  if (value === undefined) return undefined;
  return isJsonValue(value) ? JSON.parse(JSON.stringify(value)) : value;
}

export function assertPointName(pointName, who = "ctx.extensions") {
  if (typeof pointName !== "string" || !SERVICE_NAME.test(pointName)) {
    throw serviceError("bad-params", `${who}: "${String(pointName)}" is not a valid extension point name (expected <name>/v<version>)`);
  }
}

export function callerInfo(caller, essential = null) {
  const entry = entryOf(caller);
  const meta = entry?.options?.[SOURCE] ?? null;
  const plugin = entry?.options?.id ?? pluginId(caller) ?? "host";
  const isBuiltin = !entry || meta?.source === "builtin" || plugin === "host";
  const declared = meta?.declared ?? null;
  const rawReplaces = [
    ...(Array.isArray(entry?.options?.replaces) ? entry.options.replaces : []),
    ...(Array.isArray(declared?.replaces) ? declared.replaces : []),
  ];
  const replaces = [...new Set(rawReplaces)].filter((item) => typeof item === "string" && (!essential || !essential.has(item)));
  return { entry, meta, plugin, isBuiltin, declared, replaces };
}

export function remoteCallerInfo(ctx, plugin, essential = null) {
  const entry = [...(ctx?.loader?.entries?.() ?? [])].find((item) => item.options?.id === plugin) ?? null;
  const meta = entry?.options?.[SOURCE] ?? null;
  const isBuiltin = meta?.source === "builtin";
  const declared = meta?.declared ?? null;
  const rawReplaces = [
    ...(Array.isArray(entry?.options?.replaces) ? entry.options.replaces : []),
    ...(Array.isArray(declared?.replaces) ? declared.replaces : []),
  ];
  const replaces = [...new Set(rawReplaces)].filter((item) => typeof item === "string" && (!essential || !essential.has(item)));
  return { entry, meta, plugin, isBuiltin, declared, replaces };
}

export function findRemoteDefIn(definitions, yielded, pointName, plugin) {
  const active = definitions.get(pointName);
  if (active?.remote && active.owner === plugin) return active;
  const stack = yielded.get(pointName);
  return stack ? ([...stack].reverse().find((item) => item.remote && item.owner === plugin) ?? null) : null;
}

export function buildRemoteSpec(params) {
  return {
    allowHandoff: params?.allowHandoff === true,
    ...(params?.schema !== undefined ? { schema: params.schema } : {}),
    ...(params?.multiple !== undefined ? { multiple: params.multiple } : {}),
    ...(params?.description !== undefined ? { description: params.description } : {}),
    ...(params?.service ? { service: params.service } : {}),
    ...(Array.isArray(params?.services) ? { services: params.services } : {}),
  };
}

export function summarizeExtensionPoint(name, def, decl, entries) {
  return Object.freeze({
    point: name,
    owner: def?.owner ?? null,
    declaredBy: decl?.plugin ?? null,
    description: def?.description ?? decl?.description ?? null,
    multiple: def ? def.multiple : (decl?.multiple ?? true),
    defined: Boolean(def),
    count: entries.length,
    entries,
  });
}

export function createPointHandle(hub, caller, pointName, def, unregister) {
  return Object.freeze({
    get point() { return pointName; },
    get owner() { return def.owner; },
    get active() { return !def.disposed && hub.definitions.get(pointName) === def; },
    list: () => hub.entriesForHandle(pointName, def),
    invoke: (entryId, payload) => hub.invoke(pointName, def, entryId, payload),
    onChange: (listener) => {
      if (typeof listener !== "function") throw new TypeError(`extension point "${pointName}" onChange requires a function`);
      return caller.effect(() => (def.listeners.add(listener), () => def.listeners.delete(listener)), `ctx.extensions.onChange(${pointName})`);
    },
    dispose: () => (hub.undefine(pointName, def), Promise.resolve(unregister()).then(() => {})),
  });
}

export function normalizePointServices(pointName, spec = {}, existing = null) {
  const list = [];
  if (typeof spec.service === "string" && SERVICE_NAME.test(spec.service)) list.push(spec.service);
  if (Array.isArray(spec.services)) {
    for (const item of spec.services) {
      if (typeof item === "string" && SERVICE_NAME.test(item)) list.push(item);
    }
  }
  if (Array.isArray(existing?.services)) list.push(...existing.services);
  else if (typeof existing?.service === "string" && SERVICE_NAME.test(existing.service)) list.push(existing.service);
  list.push(...servicesForPoint(pointName));
  return [...new Set(list)];
}

export function canOwnPoint(info, pointName, existing, services = []) {
  if (info.isBuiltin) return { allowed: true, replacing: false };
  if (ownsService(info.plugin, pointName)) return { allowed: true, replacing: false };
  if (info.replaces.includes(pointName)) return { allowed: true, replacing: true };
  const targetServices = Array.isArray(services)
    ? services
    : typeof services === "string"
      ? [services]
      : [];
  const candidates = [...new Set([...targetServices, ...(existing?.services ?? (existing?.service ? [existing.service] : [])), ...servicesForPoint(pointName)])];
  if (candidates.some((svc) => info.replaces.includes(svc))) {
    if (!existing || existing.allowHandoff || servicesForPoint(pointName).length > 0) {
      return { allowed: true, replacing: true };
    }
  }
  return { allowed: false, replacing: false };
}

export function buildPointDef(caller, info, pointName, spec, existing, declaredSpec, auth, services) {
  const schema = spec.schema !== undefined ? spec.schema : (declaredSpec?.schema ?? existing?.schema ?? null);
  if (schema !== null && schema !== undefined) {
    const checked = validateExtensionSchema(schema, `${pointName}.schema`);
    if (!checked.ok) throw serviceError("bad-params", checked.errors.map((err) => err.message).join("; "), { point: pointName, errors: checked.errors });
  }
  if (spec.onChange !== undefined && typeof spec.onChange !== "function") {
    throw serviceError("bad-params", `ctx.extensions.define(${pointName}): spec.onChange must be a function`);
  }
  if (spec.onHandoff !== undefined && typeof spec.onHandoff !== "function") {
    throw serviceError("bad-params", `ctx.extensions.define(${pointName}): spec.onHandoff must be a function`);
  }
  return {
    point: pointName,
    owner: info.plugin,
    ctx: caller,
    isBuiltin: info.isBuiltin,
    replacing: auth.replacing,
    allowHandoff: spec.allowHandoff === true || Boolean(existing?.allowHandoff) || servicesForPoint(pointName).length > 0,
    service: services[0] ?? null,
    services,
    schema: schema ? cloneData(schema) : null,
    multiple: spec.multiple !== undefined ? Boolean(spec.multiple) : (declaredSpec?.multiple ?? existing?.multiple ?? true),
    description: spec.description ?? declaredSpec?.description ?? existing?.description ?? null,
    listeners: new Set(spec.onChange ? [spec.onChange] : []),
    onHandoff: spec.onHandoff ?? null,
    disposed: false,
  };
}

export function normalizeContributionInput(pointName, input, declared, allowRemoteCommand = false) {
  if (!isObject(input)) throw serviceError("bad-params", `ctx.extensions.contribute(${pointName}): entry must be an object`);
  if (typeof input.id !== "string" || !CONTRIBUTION_ID.test(input.id)) {
    throw serviceError("bad-params", `ctx.extensions.contribute(${pointName}): entry.id must match ${CONTRIBUTION_ID.source}`);
  }
  const order = input.order === undefined ? 0 : input.order;
  if (typeof order !== "number" || !Number.isFinite(order)) {
    throw serviceError("bad-params", `ctx.extensions.contribute(${pointName}): entry.order must be a finite number`);
  }
  let command = null;
  if (input.command !== undefined && input.command !== null) {
    if (typeof input.command !== "string" || input.command.trim() === "") {
      throw serviceError("bad-params", `ctx.extensions.contribute(${pointName}): entry.command must be a non-empty string`);
    }
    command = input.command.trim();
    const isRemoteToken = allowRemoteCommand && command.startsWith(REMOTE_CALLBACK_PREFIX);
    if (!isRemoteToken && declared && !(declared.commands ?? []).includes(command)) {
      throw serviceError("bad-params", `ctx.extensions.contribute(${pointName}): command "${command}" is not declared in fuyu.commands`);
    }
  }
  let handler = null;
  if (input.handler !== undefined && input.handler !== null) {
    if (typeof input.handler !== "function") {
      throw serviceError("bad-params", `ctx.extensions.contribute(${pointName}): entry.handler must be a function`);
    }
    handler = input.handler;
  }
  return { id: input.id, order, command, handler, data: cloneData(input.data) };
}

function normalizeDeclarativeItem(plugin, raw, index) {
  const obj = isObject(raw) ? raw : null;
  const id = obj && typeof obj.id === "string" && obj.id.trim() !== "" ? obj.id.trim() : `item-${index}`;
  const command = obj && typeof obj.command === "string" && obj.command.trim() !== "" ? obj.command.trim() : null;
  const order = obj && typeof obj.order === "number" && Number.isFinite(obj.order) ? obj.order : 0;
  const isEnvelope = Boolean(obj && Object.hasOwn(obj, "data") && Object.keys(obj).every((key) => ENVELOPE_KEYS.has(key)));
  const data = cloneData(isEnvelope ? obj.data : raw);
  return { key: `${plugin}:${id}`, id, plugin, kind: "declarative", data, order, command, handler: null, remote: false, seq: index };
}

export function scanManifestExtensions(ctx) {
  const declaredPoints = new Map();
  const declarativeByPoint = new Map();
  for (const entry of ctx?.loader?.entries?.() ?? []) {
    if (INTERNAL.has(entry.options?.name)) continue;
    const meta = entry.options?.[SOURCE];
    if (!meta || meta.rejected || entry.options?.disabled === true) continue;
    const plugin = entry.options?.id;
    if (typeof plugin !== "string" || !plugin) continue;
    const declared = meta.declared;
    if (isObject(declared?.extensionPoints)) {
      for (const [pointName, spec] of Object.entries(declared.extensionPoints)) {
        if (!SERVICE_NAME.test(pointName) || !isObject(spec) || declaredPoints.has(pointName)) continue;
        declaredPoints.set(pointName, {
          point: pointName,
          plugin,
          description: spec.description ?? null,
          schema: spec.schema ? cloneData(spec.schema) : null,
          multiple: spec.multiple !== false,
        });
      }
    }
    if (isObject(declared?.contributes)) {
      for (const [pointName, items] of Object.entries(declared.contributes)) {
        if (!SERVICE_NAME.test(pointName) || !Array.isArray(items)) continue;
        let bucket = declarativeByPoint.get(pointName);
        if (!bucket) declarativeByPoint.set(pointName, (bucket = new Map()));
        items.forEach((raw, index) => {
          const item = normalizeDeclarativeItem(plugin, raw, index);
          if (!bucket.has(item.key)) bucket.set(item.key, item);
        });
      }
    }
  }
  return { declaredPoints, declarativeByPoint };
}

export function resolveRecords(pointName, { runtimeBucket, declBucket, schema, multiple, onInvalid }) {
  const merged = new Map();
  if (runtimeBucket) for (const [key, record] of runtimeBucket.entries()) merged.set(key, record);
  if (declBucket) {
    for (const [key, record] of declBucket.entries()) {
      if (!merged.has(key)) merged.set(key, record);
    }
  }
  const valid = [];
  for (const record of merged.values()) {
    if (schema) {
      const res = validateExtensionValue(schema, record.data);
      if (!res.ok) {
        onInvalid?.(record, res.errors);
        continue;
      }
    }
    valid.push(record);
  }
  valid.sort((a, b) => a.order - b.order || a.seq - b.seq || a.key.localeCompare(b.key));
  return multiple ? valid : valid.slice(0, 1);
}

export function toPublicEntry(record, invoker = null) {
  const invocable = Boolean(record.handler || record.command);
  return Object.freeze({
    id: record.id,
    plugin: record.plugin,
    kind: record.kind,
    data: cloneData(record.data),
    order: record.order,
    ...(record.command ? { command: record.command } : {}),
    ...(invoker && invocable ? { invoke: (payload) => invoker(record.key, payload) } : {}),
  });
}

export function recordsFingerprint(records) {
  return records
    .map((record) => {
      let dataKey = "";
      try {
        dataKey = JSON.stringify(record.data) ?? "";
      } catch {
        dataKey = String(record.seq);
      }
      return `${record.key}|${record.kind}|${record.order}|${record.command ?? ""}|${dataKey}`;
    })
    .join("\n");
}
