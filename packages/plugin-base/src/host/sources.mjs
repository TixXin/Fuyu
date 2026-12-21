import { readFileSync, realpathSync, statSync } from "node:fs";
import { isAbsolute, join, relative, resolve } from "node:path";
import { activationOf, contributesOf, extensionPointsOf, fileHandlersOf, idleUnloadOf, mascotsOf, slotPointsOf, soundPacksOf, themesOf, validateManifest } from "@fuyu/plugin-manifest";
import { dataDirOf } from "./data.mjs";
import { SOURCE } from "./sources-key.mjs";
import { versionedUrl } from "./versioned.mjs";

export { SOURCE };
export const PACKAGES_DIR = "packages";
export const DEV_PREFIX = "dev";
export const INSTALLED_SOURCES = ["market", "manual"];
export const SOURCES = [...INSTALLED_SOURCES, "dev"];
export const CLIENT_ONLY = new URL("./client-only.mjs", import.meta.url).href;
const WINDOW = /^[a-z][a-z0-9-]{0,63}$/;

function rejection(reason, errors = [], missing = false) {
  return Object.assign(new Error(reason), { errors, missing });
}

function inside(root, file) {
  const path = relative(root, file);
  return Boolean(path) && !path.startsWith("..") && !isAbsolute(path);
}

function entryFile(root, path, field) {
  let file;
  try {
    file = realpathSync(join(root, ...path.split("/")));
  } catch {
    throw rejection(`${field} names ${path}, which is not in ${root}`);
  }
  if (!inside(root, file) || !statSync(file).isFile()) throw rejection(`${field} names ${path}, which is not a file inside ${root}`);
  return file;
}

function declaredOf(app) {
  return {
    provides: [...(app.provides ?? []), ...(app.replaces ?? [])],
    replaces: [...(app.replaces ?? [])],
    requires: app.requires && typeof app.requires === "object" ? { ...app.requires } : {},
    enhances: app.enhances && typeof app.enhances === "object" ? { ...app.enhances } : {},
    isolation: typeof app.isolation === "string" ? app.isolation : null,
    client: Object.keys(app.client ?? {}),
    surfaces: [...(app.surfaces ?? [])],
    slots: [...(app.slots ?? [])],
    commands: (app.commands ?? []).map((command) => command.id),
    widgetCommands: (app.commands ?? [])
      .filter((command) => Array.isArray(command.surfaces) && command.surfaces.includes("macos-widget"))
      .map((command) => command.id),
    network: [...(app.network ?? [])],
    permissions: [...(app.permissions ?? [])],
    experimental: [...(app.experimental ?? [])],
    binaries: app.binaries && typeof app.binaries === "object" ? { ...app.binaries } : {},
    runtimes: app.runtimes && typeof app.runtimes === "object" ? { ...app.runtimes } : {},
    mobile: Array.isArray(app.mobile?.surfaces) ? app.mobile.surfaces.map((surface) => ({ ...surface, methods: [...(surface.methods ?? [])], events: [...(surface.events ?? [])] })) : [],
    slotPoints: slotPointsOf(app),
    extensionPoints: extensionPointsOf(app),
    contributes: contributesOf(app),
    themes: themesOf(app),
    mascots: mascotsOf(app),
    soundPacks: soundPacksOf(app),
  };
}

function readConfigSchema(root, configPath) {
  if (configPath === undefined) return null;
  const file = entryFile(root, configPath, "fuyu.config");
  let parsed;
  try {
    parsed = JSON.parse(readFileSync(file, "utf8"));
  } catch (error) {
    throw rejection(`fuyu.config (${configPath}) is not valid JSON: ${error?.message ?? error}`);
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw rejection(`fuyu.config (${configPath}) must be a JSON object`);
  }
  return parsed;
}

export function readManifest(root, options) {
  let text;
  try {
    text = readFileSync(join(root, "package.json"), "utf8");
  } catch (error) {
    throw rejection(`there is no package.json in ${root} (${error?.code ?? error?.message ?? error})`);
  }
  let pkg;
  try {
    pkg = JSON.parse(text);
  } catch (error) {
    throw rejection(`the package.json in ${root} is not valid JSON: ${error.message}`);
  }
  const result = validateManifest(pkg, options);
  if (!result.ok) throw rejection(`its package.json does not pass the check: ${result.errors.map((issue) => issue.message).join("; ")}`, result.errors);
  const app = result.app;
  const host = app.host === undefined ? null : entryFile(root, app.host, "fuyu.host");
  const clients = Object.entries(app.client ?? {}).map(([window, path]) => {
    if (!WINDOW.test(window)) throw rejection(`fuyu.client.${window}: ${window} is not a window name`);
    return { window, file: entryFile(root, path, `fuyu.client.${window}`) };
  });
  const configSchema = readConfigSchema(root, app.config);
  return {
    package: pkg.name,
    version: pkg.version,
    engines: typeof pkg.engines?.fuyu === "string" ? pkg.engines.fuyu : null,
    kind: typeof app.kind === "string" ? app.kind : null,
    surfaces: [...(app.surfaces ?? [])],
    displayName: app.displayName ?? null,
    icon: typeof app.icon === "string" && app.icon !== "" ? app.icon : null,
    host,
    isolation: typeof app.isolation === "string" ? app.isolation : null,
    clients,
    commands: app.commands ?? [],
    fileHandlers: fileHandlersOf(app),
    network: app.network ?? [],
    permissions: app.permissions ?? [],
    experimental: app.experimental ?? [],
    desktopWidgets: app.desktopWidgets && typeof app.desktopWidgets === "object" ? { ...app.desktopWidgets } : null,
    configSchema,
    activation: activationOf(app),
    idleUnload: idleUnloadOf(app),
    requires: app.requires && typeof app.requires === "object" ? { ...app.requires } : {},
    enhances: app.enhances && typeof app.enhances === "object" ? { ...app.enhances } : {},
    inject: app.inject && typeof app.inject === "object" ? { required: [...(app.inject.required ?? [])], optional: [...(app.inject.optional ?? [])] } : null,
    declared: declaredOf(app),
  };
}

function installedRoot(id, packages) {
  let root;
  try {
    root = dataDirOf(packages, id);
  } catch {
    throw rejection(`${id} is not a package name, so it has no folder under ${packages}`);
  }
  try {
    return realpathSync(root);
  } catch {
    throw rejection(`${id} is not installed: ${root} is missing`, [], true);
  }
}

function devRoot(path, dir) {
  if (typeof path !== "string" || !path) throw rejection('a plugin with source "dev" needs path, the folder that holds its package.json');
  const root = resolve(dir, path);
  try {
    return realpathSync(root);
  } catch {
    throw rejection(`the development folder ${root} is missing`, [], true);
  }
}

function freezeMeta(meta) {
  if (!meta || typeof meta !== "object") return meta;
  if (meta.declared && typeof meta.declared === "object") Object.freeze(meta.declared);
  return Object.freeze(meta);
}

export function sourceOf(options, { dir, appVersion }) {
  const { source, id } = options;
  if (!SOURCES.includes(source)) throw rejection(`source is ${JSON.stringify(source)}; use ${SOURCES.join(", ")}`);
  if (source === "dev") {
    const root = devRoot(options.path, dir);
    return freezeMeta({ source, root, official: false, ...readManifest(root, { allowExperimental: true, official: true }) });
  }
  const root = installedRoot(id, join(dir, PACKAGES_DIR));
  const official =
    ((source === "market" && options.unreviewed !== true) || (source === "manual" && options.verified === true)) &&
    options.official === true &&
    String(id).startsWith("@fuyu/");
  const manifest = readManifest(root, { allowExperimental: false, appVersion, official });
  if (manifest.package !== id) throw rejection(`the package in ${root} is ${manifest.package}, not ${id}`);
  return freezeMeta({ source, root, official, ...manifest });
}

function hostUrl(meta) {
  if (!meta.host) return CLIENT_ONLY;
  const exclude = (meta.clients ?? []).map((client) => client.file);
  return versionedUrl(meta.root, meta.host, meta.version, { exclude });
}

export function withSource(options, context) {
  const { kind: _kind, ...rest } = options;
  try {
    const meta = sourceOf(options, context);
    return { ...rest, name: hostUrl(meta), [SOURCE]: meta };
  } catch (error) {
    return { ...rest, name: CLIENT_ONLY, [SOURCE]: freezeMeta({ source: options.source, rejected: Object.freeze({ reason: error.message, errors: error.errors ?? [], ...(error.missing ? { missing: true } : {}) }) }) };
  }
}

export function withSources(entries, context) {
  return entries.map((options) => {
    if (options === null || typeof options !== "object" || Array.isArray(options) || options[SOURCE]) return options;
    if (options.group === true && Array.isArray(options.config)) return { ...options, config: withSources(options.config, context) };
    return options.source === undefined ? options : withSource(options, context);
  });
}
