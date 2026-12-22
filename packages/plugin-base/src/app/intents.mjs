import { realpathSync, statSync } from "node:fs";
import { isAbsolute } from "node:path";
import { SEMANTIC_PAYLOAD_TYPES, isSemanticPayloadType, payloadBaseType, semanticPayloadCompatible, semanticPayloadMatches } from "@fuyu/plugin-manifest";
import { commandsV1, defineService } from "../services.mjs";
import { assertMayDrive } from "../host/service-callers.mjs";
import { serviceError } from "../host/services.mjs";
import { SOURCE } from "../host/sources.mjs";
import { INTERNAL } from "../host/status.mjs";

export const INTENTS_SERVICE_NAME = "intents/v1";
export const INTENTS_MAX_INLINE_BYTES = 256 * 1024;
export const INTENTS_MAX_PATHS = 64;

const BLOCKED_PATH_PREFIXES = [
  "/etc/",
  "/private/etc/",
  "/system/",
  "/library/keychains/",
  "/proc/",
  "/sys/",
  "/dev/",
  "/boot/",
  "/root/",
  "c:/windows/",
  "c:/programdata/microsoft/crypto/",
];

const BLOCKED_PATH_SEGMENTS = ["/.ssh/", "/.gnupg/", "/.aws/", "/.kube/"];

export const intentsDef = defineService(INTENTS_SERVICE_NAME, {
  methods: {
    find: true,
    dispatch: { timeoutMs: 30_000 },
    types: true,
  },
  events: {
    changed: true,
  },
});

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

function normalizeForSafety(filePath) {
  return filePath.replaceAll("\\", "/").toLowerCase();
}

export function checkSafePayloadFile(rawPath, field = "payload.path") {
  if (typeof rawPath !== "string" || rawPath.trim() === "" || rawPath.includes("\0") || !isAbsolute(rawPath)) {
    throw serviceError("bad-path", `${field} must be an absolute file path`, { field });
  }
  let real;
  try {
    real = realpathSync(rawPath);
  } catch {
    throw serviceError("bad-path", `${field} does not exist or cannot be accessed`, { field });
  }
  let stat;
  try {
    stat = statSync(real);
  } catch {
    throw serviceError("bad-path", `${field} cannot be read`, { field });
  }
  if (!stat.isFile()) {
    throw serviceError("bad-path", `${field} must point to a regular file`, { field });
  }
  const normalized = normalizeForSafety(real);
  const withSlash = `${normalized}/`;
  for (const prefix of BLOCKED_PATH_PREFIXES) {
    if (normalized.startsWith(prefix) || withSlash.startsWith(prefix)) {
      throw serviceError("forbidden-path", `${field} points to a protected system location`, { field });
    }
  }
  for (const segment of BLOCKED_PATH_SEGMENTS) {
    if (withSlash.includes(segment)) {
      throw serviceError("forbidden-path", `${field} points to a protected credential directory`, { field });
    }
  }
  return real;
}

function isHttpUrl(value) {
  if (typeof value !== "string" || value.trim() === "") return false;
  try {
    const parsed = new URL(value);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export function sanitizeTypedPayload(raw) {
  if (!isObject(raw)) throw serviceError("bad-params", "intents.dispatch needs a payload object");
  if (!isSemanticPayloadType(raw.type)) {
    throw serviceError("bad-params", `payload.type must be one of ${SEMANTIC_PAYLOAD_TYPES.join(", ")} or json/<schema>`);
  }
  let serialized;
  try {
    serialized = JSON.stringify(raw);
  } catch {
    throw serviceError("bad-params", "payload must be plain JSON data");
  }
  if (Buffer.byteLength(serialized, "utf8") > INTENTS_MAX_INLINE_BYTES) {
    throw serviceError("payload-too-large", `payload exceeds the ${INTENTS_MAX_INLINE_BYTES} byte inline limit; pass large files or images by path`);
  }
  const parsed = JSON.parse(serialized);
  const base = payloadBaseType(parsed.type);
  const clean = { type: parsed.type };
  if (parsed.mime !== undefined) {
    if (typeof parsed.mime !== "string" || parsed.mime.trim() === "") throw serviceError("bad-params", "payload.mime must be a non-empty string");
    clean.mime = parsed.mime.trim();
  }
  if (parsed.meta !== undefined) clean.meta = parsed.meta;
  if (parsed.text !== undefined) {
    if (typeof parsed.text !== "string") throw serviceError("bad-params", "payload.text must be a string");
    clean.text = parsed.text;
  }
  if (parsed.url !== undefined) {
    if (!isHttpUrl(parsed.url)) throw serviceError("bad-params", "payload.url must be an http or https URL");
    clean.url = parsed.url;
  }
  if (parsed.path !== undefined) {
    clean.path = checkSafePayloadFile(parsed.path, "payload.path");
    clean.grant = { access: "read-only", singleUse: true };
  }
  if (parsed.paths !== undefined) {
    if (!Array.isArray(parsed.paths) || parsed.paths.length === 0 || parsed.paths.length > INTENTS_MAX_PATHS) {
      throw serviceError("bad-params", `payload.paths must list 1 to ${INTENTS_MAX_PATHS} file paths`);
    }
    clean.paths = parsed.paths.map((item, index) => checkSafePayloadFile(item, `payload.paths[${index}]`));
    clean.grant = { access: "read-only", singleUse: true };
  }
  if (parsed.data !== undefined) clean.data = parsed.data;
  if (base === "text/plain" || base === "text/markdown") {
    if (typeof clean.text !== "string") throw serviceError("bad-params", `payload.text is required for ${parsed.type}`);
  } else if (base === "url") {
    const candidate = clean.url ?? clean.text;
    if (!isHttpUrl(candidate)) throw serviceError("bad-params", "payload.url must be an http or https URL");
    clean.url = candidate;
    if (clean.text === undefined) clean.text = candidate;
  } else if (base === "file") {
    if (clean.path === undefined) throw serviceError("bad-params", "payload.path is required for file payload");
  } else if (base === "files") {
    if (!clean.paths && clean.path) clean.paths = [clean.path];
    if (!clean.paths || clean.paths.length === 0) throw serviceError("bad-params", "payload.paths is required for files payload");
  } else if (base === "image") {
    if (clean.path === undefined && clean.url === undefined && clean.data === undefined) {
      throw serviceError("bad-params", "image payload requires path, url, or small inline data");
    }
  } else if (base === "json") {
    if (clean.data === undefined && clean.text === undefined) {
      throw serviceError("bad-params", `${parsed.type} payload requires data or JSON text`);
    }
  }
  return clean;
}

function adaptPayloadForTarget(payload, targetAccepts) {
  if (targetAccepts.includes(payload.type)) return payload;
  if (payload.type === "file" && targetAccepts.includes("files") && payload.path) {
    return { ...payload, type: "files", paths: [payload.path] };
  }
  if ((payload.type === "text/markdown" || payload.type === "url") && targetAccepts.includes("text/plain")) {
    return { ...payload, text: payload.text ?? payload.url ?? "" };
  }
  return payload;
}

function localizedMatches(value, query) {
  if (!value || typeof value !== "object") return false;
  return Object.values(value).some((item) => typeof item === "string" && item.toLowerCase().includes(query));
}

function matchesQuery(target, keywords, query) {
  if (!query) return true;
  const needle = query.toLowerCase();
  if (target.plugin.toLowerCase().includes(needle) || target.command.toLowerCase().includes(needle)) return true;
  if (localizedMatches(target.title, needle) || localizedMatches(target.pluginName, needle)) return true;
  return Array.isArray(keywords) && keywords.some((word) => typeof word === "string" && word.toLowerCase().includes(needle));
}

export class PluginIntents {
  constructor({ services } = {}) {
    this.services = services;
    this.ctx = null;
    this.handle = null;
  }

  install(ctx) {
    this.ctx = ctx;
    this.handle = this.services.provideBuiltin(ctx, intentsDef, {
      find: (params) => this.find(params),
      dispatch: (params, caller) => this.dispatch(params, caller),
      types: () => this.types(),
    });
    const emitChanged = () => this.handle?.emit("changed", this.find());
    const offStatus = ctx.on("internal/status", emitChanged);
    const offInit = ctx.on("loader/entry-init", emitChanged);
    return () => {
      offStatus();
      offInit();
      void this.handle?.dispose();
    };
  }

  types() {
    return {
      types: [...SEMANTIC_PAYLOAD_TYPES],
      maxInlineBytes: INTENTS_MAX_INLINE_BYTES,
      maxPaths: INTENTS_MAX_PATHS,
    };
  }

  scanTargets({ accepts, query, excludePlugin } = {}) {
    if (!this.ctx) return [];
    let requested = null;
    if (accepts !== undefined) {
      const list = Array.isArray(accepts) ? accepts : [accepts];
      if (list.length === 0 || !list.every(isSemanticPayloadType)) {
        throw serviceError("bad-params", `intents.find accepts must be a valid semantic payload type or non-empty list`);
      }
      requested = list;
    }
    const cleanQuery = typeof query === "string" ? query.trim() : "";
    const skip = typeof excludePlugin === "string" && excludePlugin !== "" ? excludePlugin : null;
    const found = [];
    for (const entry of this.ctx.loader?.entries() ?? []) {
      if (INTERNAL.has(entry.options.name)) continue;
      const id = entry.options.id;
      if (skip && id === skip) continue;
      const meta = entry.options[SOURCE];
      if (entry.options.disabled === true || meta?.rejected) continue;
      const dormant = entry.innerFiber?.state !== 2;
      for (const cmd of meta?.commands ?? []) {
        if (!Array.isArray(cmd.accepts) || cmd.accepts.length === 0) continue;
        const validAccepts = cmd.accepts.filter(isSemanticPayloadType);
        if (validAccepts.length === 0) continue;
        let exact = true;
        if (requested) {
          const matched = requested.some((offered) => semanticPayloadCompatible(offered, validAccepts));
          if (!matched) continue;
          exact = requested.some((offered) => validAccepts.includes(offered));
        }
        const target = {
          plugin: id,
          pluginName: meta?.displayName ?? null,
          command: cmd.id,
          title: cmd.title,
          mode: cmd.mode === "view" ? "view" : "run",
          accepts: [...validAccepts],
          produces: Array.isArray(cmd.produces) ? cmd.produces.filter(isSemanticPayloadType) : [],
          ...(typeof meta?.icon === "string" && meta.icon !== "" ? { icon: meta.icon } : {}),
          dormant,
        };
        if (!matchesQuery(target, cmd.keywords, cleanQuery)) continue;
        found.push({ target, exact });
      }
    }
    found.sort((a, b) => {
      if (a.exact !== b.exact) return a.exact ? -1 : 1;
      return a.target.plugin.localeCompare(b.target.plugin) || a.target.command.localeCompare(b.target.command);
    });
    return found.map((item) => item.target);
  }

  find(params = {}) {
    if (params !== null && params !== undefined && !isObject(params)) {
      throw serviceError("bad-params", "intents.find params must be an object");
    }
    return { targets: this.scanTargets(params ?? {}) };
  }

  resolveCommand(plugin, command) {
    for (const entry of this.ctx?.loader?.entries() ?? []) {
      if (INTERNAL.has(entry.options.name)) continue;
      if (entry.options.id !== plugin) continue;
      const meta = entry.options[SOURCE];
      if (entry.options.disabled === true || meta?.rejected) {
        throw serviceError("unavailable", `plugin ${plugin} is disabled or unavailable`, { plugin });
      }
      const cmd = (meta?.commands ?? []).find((item) => item.id === command);
      if (!cmd) {
        throw serviceError("not-found", `command ${command} is not declared by plugin ${plugin}`, { plugin, command });
      }
      return { entry, meta, cmd };
    }
    throw serviceError("not-found", `plugin ${plugin} is not installed`, { plugin, command });
  }

  async dispatch(params = {}, caller = null) {
    if (!isObject(params)) throw serviceError("bad-params", "intents.dispatch needs { plugin, command, payload }");
    const { plugin, command, payload } = params;
    if (typeof plugin !== "string" || !plugin || typeof command !== "string" || !command) {
      throw serviceError("bad-params", "intents.dispatch needs { plugin, command, payload }");
    }
    assertMayDrive(this.ctx, caller, plugin, command);
    const cleanPayload = sanitizeTypedPayload(payload);
    const { cmd } = this.resolveCommand(plugin, command);
    const declaredAccepts = Array.isArray(cmd.accepts) ? cmd.accepts.filter(isSemanticPayloadType) : [];
    if (!declaredAccepts.some((accepted) => semanticPayloadMatches(cleanPayload.type, accepted))) {
      throw serviceError("incompatible-payload", `command ${command} of ${plugin} does not accept ${cleanPayload.type}`, {
        plugin,
        command,
        payloadType: cleanPayload.type,
        accepts: declaredAccepts,
      });
    }
    const delivered = adaptPayloadForTarget(cleanPayload, declaredAccepts);
    const mode = cmd.mode === "view" ? "view" : "run";
    if (mode === "view") {
      return {
        ok: true,
        mode: "view",
        output: null,
        open: { plugin, command, args: { payload: delivered } },
      };
    }
    const args = {
      payload: delivered,
      ...(delivered.text !== undefined ? { text: delivered.text } : {}),
      ...(delivered.url !== undefined ? { url: delivered.url } : {}),
      ...(delivered.paths ? { files: delivered.paths } : delivered.path ? { files: [delivered.path] } : {}),
    };
    const commands = this.ctx.services.get(commandsV1);
    const output = await commands.run({ plugin, command, args });
    return { ok: true, mode: "run", output };
  }
}

export async function resolveCommandViewHandoff(ctx, result) {
  if (!result?.handoff) return result;
  if (result.handoff.target) {
    const intents = ctx?.services?.get(intentsDef);
    if (!intents) throw serviceError("failed", "intents/v1 is not available");
    const dispatched = await intents.dispatch({
      plugin: result.handoff.target.plugin,
      command: result.handoff.target.command,
      payload: result.handoff.payload,
    });
    if (dispatched?.open) {
      result.push = { plugin: dispatched.open.plugin, command: dispatched.open.command, args: dispatched.open.args };
    }
    delete result.handoff;
  } else {
    result.handoff.payload = sanitizeTypedPayload(result.handoff.payload);
  }
  return result;
}
