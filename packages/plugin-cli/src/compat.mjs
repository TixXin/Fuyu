import { HOST_EXPORTS, INTERFACES } from "@fuyu/plugin-base/protocol";
import { compareVersions, isValidRange, minVersion } from "@fuyu/plugin-manifest";
import { APP_ENGINE } from "./app/engines.mjs";

const NAMED_IMPORT = /^(?:import|export)\s+(?:[A-Za-z_$][\w$]*\s*,\s*)?\{([^}]+)\}\s*from\s*["']([^"']+)["']/gm;

function named(value, path) {
  if (!Array.isArray(value)) return [];
  return value.flatMap((name, index) => (typeof name === "string" && name.trim() !== "" ? [{ name, path: `${path}[${index}]` }] : []));
}

export function stableNames(interfaces = INTERFACES) {
  return Object.entries(interfaces)
    .filter(([, item]) => item.experimental !== true)
    .flatMap(([name, item]) => (item.experimentalAs ? [name, item.experimentalAs] : [name]));
}

export function engineFloor(engine = APP_ENGINE) {
  return typeof engine === "string" ? minVersion(engine) : null;
}

const LIFECYCLE = /\blifecycle\s*\??\.\s*(?:onSuspend|onResume)\b/;
const SLOTS_DEFINE = /\bslots\s*\??\.\s*define\s*\(/;

export function usedFeatures(sources) {
  const out = [];
  if (LIFECYCLE.test(sources)) out.push("ctx.lifecycle");
  if (SLOTS_DEFINE.test(sources)) out.push("ctx.slots.define");
  return out;
}

function parseImportNames(block) {
  const names = [];
  for (const part of block.split(",")) {
    const trimmed = part.trim();
    if (!trimmed) continue;
    const raw = trimmed.split(/\s+as\s+/)[0].trim();
    const unquoted = raw.replace(/^["']|["']$/g, "");
    if (unquoted) names.push(unquoted);
  }
  return names;
}

function resolveSharedModule(specifier, shared) {
  if (!shared || typeof shared !== "object") return specifier;
  for (const [name, target] of Object.entries(shared)) {
    if (specifier === name || specifier === target || specifier === `/${target}` || specifier.endsWith(`/${target}`)) return name;
  }
  return specifier;
}

function collectNamedImports(code, { scope, path, shared = null, seen, out }) {
  if (typeof code !== "string" || !code) return;
  for (const match of code.matchAll(NAMED_IMPORT)) {
    const module = shared ? resolveSharedModule(match[2], shared) : match[2];
    for (const name of parseImportNames(match[1])) {
      const key = `${path}\0${module}\0${name}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push({ module, name, path, scope });
    }
  }
}

export function namedHostImports({ host = null, clients = [], shared = null, appKey = "fuyu" } = {}) {
  const seen = new Set();
  const out = [];
  if (host?.text) collectNamedImports(host.text, { scope: "host", path: `${appKey}.host`, seen, out });
  for (const client of clients) {
    if (client?.text) collectNamedImports(client.text, { scope: "window", path: `${appKey}.client`, shared, seen, out });
  }
  return out;
}

function activationUses(list, path) {
  return named(list, path).flatMap((use) => {
    const at = use.name.indexOf(":");
    return at < 0 ? [] : [{ name: use.name.slice(0, at + 1), path: use.path, required: true }];
  });
}

function importUses(imports, hostExports, interfaces = INTERFACES) {
  if (!Array.isArray(imports) || !hostExports || typeof hostExports !== "object") return [];
  const moduleSince = new Map(Object.values(interfaces).flatMap((item) => (item.module ? [[item.module, item.since]] : [])));
  return imports.flatMap((item) => {
    const table = hostExports[item.module];
    const since = table && Object.hasOwn(table, item.name) ? table[item.name] : null;
    if (typeof since !== "string") return [];
    const baseSince = moduleSince.get(item.module);
    if (baseSince && compareVersions(since, baseSince) <= 0) return [];
    return [{ name: `${item.module}#${item.name}`, importName: item.name, module: item.module, scope: item.scope ?? "host", path: item.path, since, required: true }];
  });
}

export function interfaceUses(pkg, { appKey = "fuyu", modules = [], features = [], interfaces = INTERFACES } = {}) {
  const app = pkg?.[appKey];
  if (!app || typeof app !== "object" || Array.isArray(app)) return [];
  const inject = app.inject && typeof app.inject === "object" && !Array.isArray(app.inject) ? app.inject : {};
  const byModule = new Map(Object.entries(interfaces).flatMap(([name, item]) => (item.module ? [[item.module, name]] : [])));
  const hasSlotPoints = app.slotPoints && typeof app.slotPoints === "object" && !Array.isArray(app.slotPoints) && Object.keys(app.slotPoints).length > 0;
  return [
    ...named(inject.required, `${appKey}.inject.required`).map((use) => ({ ...use, required: true, injected: true })),
    ...named(inject.optional, `${appKey}.inject.optional`).map((use) => ({ ...use, required: false, injected: true })),
    ...named(app.slots, `${appKey}.slots`).map((use) => ({ ...use, required: true })),
    ...activationUses(app.activation, `${appKey}.activation`),
    ...(hasSlotPoints ? [{ name: "fuyu.slotPoints", path: `${appKey}.slotPoints`, required: true }] : []),
    ...features.map((name) => ({ name, path: name === "ctx.slots.define" ? `${appKey}.client` : `${appKey}.host`, required: true })),
    ...modules.filter((specifier) => byModule.has(specifier)).map((specifier) => ({ name: byModule.get(specifier), path: `${appKey}.client`, required: true, module: specifier })),
  ].filter((use) => Object.hasOwn(interfaces, use.name));
}

export function neededVersion(pkg, options = {}) {
  const interfaces = options.interfaces ?? INTERFACES;
  const hostExports = options.hostExports ?? HOST_EXPORTS;
  const floor = options.floor === undefined ? engineFloor() : options.floor;
  const uses = [...interfaceUses(pkg, options), ...importUses(options.imports, hostExports, interfaces)];
  return uses
    .filter((use) => use.required)
    .map((use) => use.since ?? interfaces[use.name].since)
    .reduce((highest, since) => (highest === null || compareVersions(since, highest) > 0 ? since : highest), floor);
}

function deprecation(use, interfaces) {
  const info = interfaces[use.name]?.deprecated;
  if (!info) return [];
  const instead = info.use ? `: use "${info.use}" instead` : "";
  const note = info.note ? ` (${info.note})` : "";
  return [{ path: use.path, code: "deprecated", message: `"${use.name}" is deprecated since Fuyu ${info.since}${instead}${note}` }];
}

function subject(use) {
  if (use.importName) return `${use.scope} code imports "${use.importName}" from ${JSON.stringify(use.module)}, which`;
  return use.module ? `window code imports "${use.module}" (${use.name}), which` : `"${use.name}"`;
}

export function checkCompat(pkg, options = {}) {
  const appKey = options.appKey ?? "fuyu";
  const interfaces = options.interfaces ?? INTERFACES;
  const hostExports = options.hostExports ?? HOST_EXPORTS;
  const floor = options.floor === undefined ? engineFloor() : options.floor;
  const uses = interfaceUses(pkg, { appKey, modules: options.modules ?? [], features: options.features ?? [], interfaces });
  const namedUses = importUses(options.imports, hostExports, interfaces);
  const warnings = uses.flatMap((use) => deprecation(use, interfaces));
  const range = pkg?.engines?.[appKey];
  const lowest = typeof range === "string" && isValidRange(range) ? minVersion(range) : null;
  if (lowest === null) return { errors: [], warnings };
  const oldest = floor !== null && compareVersions(lowest, floor) < 0 ? floor : lowest;
  const sinceOf = (use) => use.since ?? interfaces[use.name].since;
  const late = [...uses, ...namedUses].filter((use) => use.required && compareVersions(sinceOf(use), oldest) > 0);
  const needed = late.map(sinceOf).sort(compareVersions).at(-1);
  const errors = late.map((use) => ({
    path: use.path,
    code: "engines-too-low",
    message: `${subject(use)} came in Fuyu ${sinceOf(use)}, but engines.${appKey} "${range}" lets Fuyu ${oldest} install the plugin: write ">=${needed}"${use.injected ? `, or move it to ${appKey}.inject.optional and check that it is there before using it` : ""}`,
  }));
  return { errors, warnings };
}
