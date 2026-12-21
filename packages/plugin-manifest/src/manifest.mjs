import { checkActivation, checkIdleUnload } from "./activation.mjs";
import { checkMascots, checkSoundPacks, checkThemes } from "./assets.mjs";
import { checkBinaries, checkRuntimes } from "./binaries.mjs";
import { COMMAND_MENUS, COMMAND_MODES, MAX_COMMAND_KEYWORDS, MAX_COMMAND_WHEN_APPS, MAX_FALLBACK_COMMANDS, checkCommands } from "./commands.mjs";
import { checkContributes, checkExtensionPoints } from "./extensions.mjs";
import { checkFileHandlers } from "./fileHandlers.mjs";
import { MAX_COMMAND_PAYLOAD_TYPES, SEMANTIC_PAYLOAD_TYPES, isSemanticPayloadType, payloadBaseType, semanticPayloadCompatible, semanticPayloadMatches } from "./intents.mjs";
import { checkPluginName, ownsService, parseRepository, SERVICE_NAME, serviceScope } from "./names.mjs";
import { isValidRange, isValidVersion, satisfies } from "./semver.mjs";
import { checkSlotPoints } from "./slotPoints.mjs";

export { COMMAND_MENUS, COMMAND_MODES, MAX_COMMAND_KEYWORDS, MAX_COMMAND_PAYLOAD_TYPES, MAX_COMMAND_WHEN_APPS, MAX_FALLBACK_COMMANDS, SEMANTIC_PAYLOAD_TYPES, isSemanticPayloadType, payloadBaseType, semanticPayloadCompatible, semanticPayloadMatches };

export const DEFAULT_APP_KEY = "fuyu";
export const DEFAULT_OFFICIAL_SCOPE = "fuyu";
export const MANIFEST_VERSION = 1;
export const REQUIRED_LOCALES = ["zh-CN", "en"];
export const DEFAULT_CATEGORIES = ["productivity", "todos", "developer", "media", "messages", "information", "utilities"];
export const PLATFORMS = ["windows", "macos", "linux"];
export const PLUGIN_KINDS = ["island", "desktop-widget", "hybrid"];
export const ISOLATION_MODES = ["worker", "process"];
export const DESKTOP_WIDGET_SIZES = ["s", "m", "l", "w", "xl"];
export const SYSTEM_WRITE_PERMISSIONS = ["system:audio", "system:display", "system:power", "system:apps", "system:radio"];
export const POINTER_PERMISSIONS = ["pointer:region", "pointer:global"];
export const COMPUTER_PERMISSIONS = ["computer:read", "computer:control"];
export const INPUT_PERMISSIONS = ["input:simulate"];
export const MCP_PERMISSIONS = ["mcp:client"];
export const SELECTION_PERMISSIONS = ["selection:read"];
export const WINDOWS_PERMISSIONS = ["windows:read", "windows:write", "windows:above-fullscreen"];
export const NOTIFICATION_PERMISSIONS = ["notifications:show"];
export const DESKTOP_PERMISSIONS = ["desktop:bounds", "desktop:layout", "desktop:media"];
export const SETTINGS_KV_PERMISSIONS = ["settings:desktop-widgets"];
export const CLIPBOARD_PERMISSIONS = ["clipboard:rich"];
export const CAPTURE_PERMISSIONS = ["capture:screen"];
export const OCR_PERMISSIONS = ["ocr:read"];
export const DRAG_PERMISSIONS = ["drag:files"];
export const BIOMETRICS_PERMISSIONS = ["biometrics:authenticate"];
export const AGENT_TRANSCRIPT_PERMISSIONS = ["agents:transcript"];
export const ISLAND_SURFACE_PERMISSIONS = [
  "island:surface-elevated",
  "island:surface-force-reveal",
  "island:surface-urgent-page",
  "island:surface-status",
];
export const PERMISSIONS = [
  "approvals:read",
  "approvals:decide",
  "approvals:submit",
  "system:read",
  ...SYSTEM_WRITE_PERMISSIONS,
  ...POINTER_PERMISSIONS,
  ...COMPUTER_PERMISSIONS,
  ...INPUT_PERMISSIONS,
  ...MCP_PERMISSIONS,
  ...SELECTION_PERMISSIONS,
  ...WINDOWS_PERMISSIONS,
  ...NOTIFICATION_PERMISSIONS,
  ...DESKTOP_PERMISSIONS,
  ...SETTINGS_KV_PERMISSIONS,
  ...CLIPBOARD_PERMISSIONS,
  ...CAPTURE_PERMISSIONS,
  ...OCR_PERMISSIONS,
  ...DRAG_PERMISSIONS,
  ...BIOMETRICS_PERMISSIONS,
  ...AGENT_TRANSCRIPT_PERMISSIONS,
  ...ISLAND_SURFACE_PERMISSIONS,
];
export const MAX_SCREENSHOTS = 6;
export const MOBILE_LEVELS = ["read", "write", "control"];
export const MAX_MOBILE_SURFACES = 8;
export const MAX_MOBILE_MEMBERS = 16;
export const MOBILE_SURFACE_ID = /^[a-z][a-z0-9-]{0,31}$/;
export const MOBILE_MEMBER = /^[A-Za-z][A-Za-z0-9]{0,31}$/;
export const GENERATED_FIELDS = ["nodeApis", "builtWith"];

export const NPM_FIELDS = [
  "name", "version", "type", "description", "author", "contributors", "maintainers", "license", "homepage", "repository", "bugs",
  "funding", "keywords", "files", "engines", "private", "main", "module", "exports", "imports", "types", "typings", "scripts",
  "dependencies", "devDependencies", "peerDependencies", "peerDependenciesMeta", "optionalDependencies", "bundleDependencies",
  "bundledDependencies", "overrides", "packageManager", "publishConfig", "sideEffects", "workspaces", "os", "cpu", "browser",
  "directories", "man", "bin", "config", "$schema",
];

export const APP_FIELDS = [
  "manifest", "kind", "displayName", "description", "icon", "categories", "screenshots", "preview", "platforms", "host", "isolation", "client", "inject",
  "requires", "enhances", "provides", "replaces", "slots", "slotPoints", "extensionPoints", "contributes", "commands", "network", "permissions", "config", "desktopWidgets", "experimental", "nodeApis", "builtWith", "activation", "idleUnload",
  "mobile", "binaries", "runtimes", "fileHandlers", "themes", "mascots", "soundPacks",
];

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const isText = (value) => typeof value === "string" && value.trim() !== "";
const HOSTNAME = /^(?:\*\.)?(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z][a-z0-9-]{0,62}$|^localhost$/;
const SPEC = /^[A-Za-z0-9@][A-Za-z0-9@._/:-]*$/;
const DESKTOP_WIDGET_ID = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$/;

export function isSafeRelativePath(path) {
  if (!isText(path) || path.includes("\\") || path.includes("\0") || path.startsWith("/") || /^[A-Za-z]:/.test(path)) return false;
  return path.split("/").every((part) => part !== "" && part !== "." && part !== "..");
}

function createChecker() {
  const errors = [];
  const warnings = [];
  const error = (path, code, message) => errors.push({ path, code, message });
  const warn = (path, code, message) => warnings.push({ path, code, message });
  const unknown = (object, known, prefix) => {
    for (const key of Object.keys(object)) if (!known.includes(key)) warn(`${prefix}${key}`, "unknown", `${prefix}${key} is not a known field and is ignored`);
  };
  const localized = (value, path, required) => {
    if (value === undefined) {
      if (required) error(path, "required", `${path} is required`);
      return;
    }
    if (!isObject(value)) return error(path, "localized", `${path} must map languages to text, e.g. { "zh-CN": "…", "en": "…" }`);
    for (const locale of REQUIRED_LOCALES) if (!isText(value[locale])) error(`${path}.${locale}`, "required", `${path} needs "${locale}" text`);
    for (const [locale, text] of Object.entries(value)) if (typeof text !== "string") error(`${path}.${locale}`, "type", `${path}.${locale} must be text`);
  };
  const strings = (value, path, test = isText, what = "non-empty text") => {
    if (value === undefined) return;
    if (!Array.isArray(value)) return error(path, "type", `${path} must be a list`);
    value.forEach((item, index) => {
      if (!test(item)) error(`${path}[${index}]`, "type", `${path}[${index}] must be ${what}`);
    });
    const seen = new Set();
    for (const item of value) {
      if (seen.has(item)) warn(path, "duplicate", `${path} lists "${item}" more than once`);
      seen.add(item);
    }
  };
  const file = (value, path, required, extensions) => {
    if (value === undefined) {
      if (required) error(path, "required", `${path} is required`);
      return;
    }
    if (!isSafeRelativePath(value)) return error(path, "path", `${path} must be a relative path inside the package, with "/" and no ".."`);
    if (extensions && !extensions.some((extension) => value.toLowerCase().endsWith(extension))) {
      error(path, "path", `${path} must end with ${extensions.join(" or ")}`);
    }
  };
  return { errors, warnings, error, warn, unknown, localized, strings, file };
}

function checkPackage(pkg, check, options) {
  const { error, unknown, strings } = check;
  const appKey = options.appKey;
  if (!isText(pkg.name)) error("name", "required", "name is required");
  else {
    const problem = checkPluginName(pkg.name, pkg.repository, options);
    if (problem) error("name", problem.code, problem.message);
  }
  if (!isText(pkg.version)) error("version", "required", "version is required");
  else if (!isValidVersion(pkg.version) || pkg.version.startsWith("v")) error("version", "semver", `version "${pkg.version}" is not semver (e.g. 1.2.0)`);
  if (pkg.type !== "module") error("type", "module", 'type must be "module"');
  if (!isText(pkg.license)) error("license", "required", "license is required (an SPDX id such as MIT)");
  else if (pkg.license.trim().toUpperCase() === "UNLICENSED") error("license", "license", "plugins must be open source: UNLICENSED is not accepted");
  if (pkg.repository === undefined) error("repository", "required", 'repository is required (e.g. "github:owner/name")');
  else if (!parseRepository(pkg.repository)) error("repository", "repository", "repository must name a source repository, e.g. github:owner/name");
  if (!isObject(pkg.engines) || pkg.engines[appKey] === undefined) error(`engines.${appKey}`, "required", `engines.${appKey} is required`);
  else if (!isText(pkg.engines[appKey]) || !isValidRange(pkg.engines[appKey])) {
    error(`engines.${appKey}`, "range", `engines.${appKey} must be a semver range such as ">=0.3.11"`);
  } else if (options.appVersion !== undefined && !satisfies(options.appVersion, pkg.engines[appKey], { includePrerelease: true })) {
    error(`engines.${appKey}`, "engine", `needs ${appKey} ${pkg.engines[appKey]}, this is ${options.appVersion}`);
  }
  if (pkg.description !== undefined && typeof pkg.description !== "string") error("description", "type", "description must be text");
  if (pkg.homepage !== undefined && !isText(pkg.homepage)) error("homepage", "type", "homepage must be a URL");
  strings(pkg.keywords, "keywords");
  strings(pkg.files, "files");
  unknown(pkg, [...NPM_FIELDS, appKey], "");
}

function checkDependencyMap(value, field, check, pluginName) {
  if (value === undefined) return;
  if (!isObject(value)) return check.error(field, "type", `${field} must map plugin names to version ranges`);
  for (const [name, range] of Object.entries(value)) {
    if (!/^@[^/]+\/[^/]+$/.test(name)) check.error(`${field}.${name}`, "name", `${field}.${name}: plugins are named @scope/name`);
    else if (pluginName && name === pluginName) check.error(`${field}.${name}`, "self-dependency", `${field}.${name}: a plugin cannot list itself`);
    if (!isText(range) || !isValidRange(range)) check.error(`${field}.${name}`, "range", `${field}.${name} must be a semver range`);
  }
}

function checkDependencyOverlap(requires, enhances, check) {
  if (!isObject(requires) || !isObject(enhances)) return;
  for (const name of Object.keys(enhances)) {
    if (Object.hasOwn(requires, name)) {
      check.warn(`enhances.${name}`, "duplicate-dependency", `enhances.${name} is already listed in requires`);
    }
  }
}

function checkProvides(app, pluginName, path, check) {
  if (!Array.isArray(app.provides)) return;
  const replaces = Array.isArray(app.replaces) ? app.replaces : [];
  const scope = serviceScope(pluginName);
  app.provides.forEach((service, index) => {
    if (typeof service !== "string" || !SERVICE_NAME.test(service) || replaces.includes(service) || ownsService(pluginName, service)) return;
    const hint = scope ? `name it ${scope}.<name>/v1` : "only a plugin named @scope/name, with a scope of lowercase letters, digits and dashes, can provide services";
    check.error(`${path}[${index}]`, "service-scope", `${path}[${index}]: ${service} is not under this plugin's scope; ${hint}, or list a built-in service in replaces to replace it`);
  });
}

function checkScreenshots(value, path, check) {
  if (value === undefined) return;
  if (!Array.isArray(value)) return check.error(path, "type", `${path} must be a list`);
  if (value.length > MAX_SCREENSHOTS) check.error(path, "too-many", `at most ${MAX_SCREENSHOTS} screenshots`);
  value.forEach((shot, index) => {
    const at = `${path}[${index}]`;
    if (!isObject(shot)) return check.error(at, "type", `${at} must be an object`);
    check.file(shot.path, `${at}.path`, true, [".png", ".jpg", ".jpeg", ".webp"]);
    check.localized(shot.caption, `${at}.caption`, false);
    check.unknown(shot, ["path", "caption"], `${at}.`);
  });
}

function checkDesktopWidgets(value, path, check) {
  if (value === undefined) return;
  if (!isObject(value)) return check.error(path, "type", `${path} must be an object`);
  if (value.defaultSize !== undefined && !DESKTOP_WIDGET_SIZES.includes(value.defaultSize)) {
    check.error(`${path}.defaultSize`, "type", `${path}.defaultSize must be one of ${DESKTOP_WIDGET_SIZES.join(", ")}`);
  }
  if (value.resizable !== undefined && typeof value.resizable !== "boolean") {
    check.error(`${path}.resizable`, "type", `${path}.resizable must be true or false`);
  }
  if (value.supportsFrameless !== undefined && typeof value.supportsFrameless !== "boolean") {
    check.error(`${path}.supportsFrameless`, "type", `${path}.supportsFrameless must be true or false`);
  }
  if (value.lockChrome !== undefined && typeof value.lockChrome !== "boolean") {
    check.error(`${path}.lockChrome`, "type", `${path}.lockChrome must be true or false`);
  }
  if (value.widgets !== undefined) {
    check.strings(
      value.widgets,
      `${path}.widgets`,
      (item) => typeof item === "string" && DESKTOP_WIDGET_ID.test(item),
      "a widget id of 1-64 letters, digits, ., _, : or -",
    );
  }
  check.unknown(value, ["defaultSize", "resizable", "supportsFrameless", "lockChrome", "widgets"], `${path}.`);
}

function checkMobileMembers(value, path, check, required) {
  if (value === undefined && !required) return;
  if (!Array.isArray(value) || (required && value.length === 0) || value.length > MAX_MOBILE_MEMBERS) {
    return check.error(path, "type", `${path} must list ${required ? "1" : "0"}-${MAX_MOBILE_MEMBERS} names`);
  }
  value.forEach((item, index) => {
    if (typeof item !== "string" || !MOBILE_MEMBER.test(item)) check.error(`${path}[${index}]`, "type", `${path}[${index}] must be a name like getQuotes`);
  });
  if (new Set(value).size !== value.length) check.error(path, "duplicate", `${path} lists a name twice`);
}

function checkMobileView(surface, at, check, commands) {
  const command = Array.isArray(commands) ? commands.find((item) => isObject(item) && item.id === surface.view) : undefined;
  if (typeof surface.view !== "string") check.error(`${at}.view`, "type", `${at}.view must be the id of a view command`);
  else if (!command) check.error(`${at}.view`, "unknown-command", `${at}.view ${surface.view} is not a command of this plugin`);
  else if (command.mode !== "view") check.error(`${at}.view`, "not-view", `${at}.view ${surface.view} must be a command with mode "view"`);
  if (surface.methods !== undefined) check.error(`${at}.methods`, "view-methods", `${at}.methods must be left out when the surface has a view: the phone gets refresh and the view's actions`);
  if (surface.events !== undefined) check.error(`${at}.events`, "view-events", `${at}.events must be left out when the surface has a view`);
  const stale = surface.staleAfterMs;
  if (stale !== undefined && (!Number.isInteger(stale) || stale < 10000 || stale > 86400000)) check.error(`${at}.staleAfterMs`, "type", `${at}.staleAfterMs must be a whole number of milliseconds from 10000 to 86400000`);
}

function checkMobile(value, path, check, commands) {
  if (value === undefined) return;
  if (!isObject(value)) return check.error(path, "type", `${path} must be { surfaces: [...] }`);
  check.unknown(value, ["surfaces"], `${path}.`);
  const surfaces = value.surfaces;
  if (!Array.isArray(surfaces) || surfaces.length === 0 || surfaces.length > MAX_MOBILE_SURFACES) {
    return check.error(`${path}.surfaces`, "type", `${path}.surfaces must list 1-${MAX_MOBILE_SURFACES} surfaces`);
  }
  const ids = new Set();
  surfaces.forEach((surface, index) => {
    const at = `${path}.surfaces[${index}]`;
    if (!isObject(surface)) return check.error(at, "type", `${at} must be { id, level, methods, events? }`);
    if (typeof surface.id !== "string" || !MOBILE_SURFACE_ID.test(surface.id)) check.error(`${at}.id`, "type", `${at}.id must be 1-32 lowercase letters, digits or -, starting with a letter`);
    else if (ids.has(surface.id)) check.error(`${at}.id`, "duplicate", `${at}.id ${surface.id} is used twice`);
    else ids.add(surface.id);
    if (!MOBILE_LEVELS.includes(surface.level)) check.error(`${at}.level`, "type", `${at}.level must be one of ${MOBILE_LEVELS.join(", ")}`);
    if (surface.view === undefined) {
      checkMobileMembers(surface.methods, `${at}.methods`, check, true);
      if (surface.staleAfterMs !== undefined) check.error(`${at}.staleAfterMs`, "type", `${at}.staleAfterMs only applies to surfaces with a view`);
    } else {
      checkMobileView(surface, at, check, commands);
    }
    checkMobileMembers(surface.events, `${at}.events`, check, false);
    check.unknown(surface, ["id", "level", "methods", "events", "view", "staleAfterMs"], `${at}.`);
  });
}

function checkApp(app, check, options) {
  const { error, warn, strings, file, localized } = check;
  const p = `${options.appKey}.`;
  if (app.manifest !== MANIFEST_VERSION) error(`${p}manifest`, "manifest", `${p}manifest must be ${MANIFEST_VERSION}`);
  if (app.kind !== undefined && !PLUGIN_KINDS.includes(app.kind)) {
    error(`${p}kind`, "type", `${p}kind must be one of ${PLUGIN_KINDS.join(", ")}`);
  }
  localized(app.displayName, `${p}displayName`, true);
  localized(app.description, `${p}description`, true);
  file(app.icon, `${p}icon`, true, [".png", ".svg"]);
  if (!Array.isArray(app.categories) || app.categories.length === 0) error(`${p}categories`, "required", `${p}categories needs at least one category`);
  else strings(app.categories, `${p}categories`, (item) => options.categories.includes(item), `one of ${options.categories.join(", ")}`);
  checkScreenshots(app.screenshots, `${p}screenshots`, check);
  if (app.preview !== undefined && typeof app.preview !== "boolean") error(`${p}preview`, "type", `${p}preview must be true or false`);
  strings(app.platforms, `${p}platforms`, (item) => PLATFORMS.includes(item), `one of ${PLATFORMS.join(", ")}`);
  file(app.host, `${p}host`, false, [".js", ".mjs"]);
  if (app.isolation !== undefined) {
    if (!ISOLATION_MODES.includes(app.isolation)) error(`${p}isolation`, "type", `${p}isolation must be one of ${ISOLATION_MODES.join(", ")}`);
    else if (app.isolation === "process" && app.host === undefined) error(`${p}isolation`, "isolation-requires-host", `${p}isolation "process" requires ${p}host`);
  }
  if (app.client !== undefined) {
    if (!isObject(app.client)) error(`${p}client`, "type", `${p}client must map window names to entry files`);
    else for (const [window, entry] of Object.entries(app.client)) file(entry, `${p}client.${window}`, true, [".js", ".mjs"]);
  }
  if (app.inject !== undefined) {
    if (!isObject(app.inject)) error(`${p}inject`, "type", `${p}inject must be { required, optional }`);
    else {
      strings(app.inject.required, `${p}inject.required`);
      strings(app.inject.optional, `${p}inject.optional`);
      check.unknown(app.inject, ["required", "optional"], `${p}inject.`);
    }
  }
  checkDependencyMap(app.requires, "requires", check, options.name);
  checkDependencyMap(app.enhances, "enhances", check, options.name);
  checkDependencyOverlap(app.requires, app.enhances, check);
  if (!options.builtin) checkProvides(app, options.name, `${p}provides`, check);
  for (const key of ["provides", "replaces", "slots", "experimental"]) strings(app[key], `${p}${key}`);
  checkSlotPoints(app, options.name, `${p}slotPoints`, check, { ...options, permissionsCatalog: PERMISSIONS });
  checkExtensionPoints(app, options.name, `${p}extensionPoints`, check, options);
  checkContributes(app, `${p}contributes`, check);
  strings(app.network, `${p}network`, (item) => typeof item === "string" && HOSTNAME.test(item), "a lowercase host name such as api.example.com");
  strings(app.permissions, `${p}permissions`, (item) => PERMISSIONS.includes(item), `one of ${PERMISSIONS.join(", ")}`);
  for (const perm of ["approvals:decide", "approvals:submit"]) {
    if (Array.isArray(app.permissions) && app.permissions.includes(perm) && !app.permissions.includes("approvals:read")) {
      error(`${p}permissions`, "permission-requires", `${p}permissions: "${perm}" also requires "approvals:read"`);
    }
  }
  if (Array.isArray(app.permissions) && !app.permissions.includes("system:read")) {
    for (const perm of SYSTEM_WRITE_PERMISSIONS) {
      if (app.permissions.includes(perm)) {
        error(`${p}permissions`, "permission-requires", `${p}permissions: "${perm}" also requires "system:read"`);
      }
    }
  }
  if (Array.isArray(app.permissions) && app.permissions.includes("windows:write") && !app.permissions.includes("windows:read")) {
    error(`${p}permissions`, "permission-requires", `${p}permissions: "windows:write" also requires "windows:read"`);
  }
  checkCommands(app.commands, `${p}commands`, check, { permissions: app.permissions, appKey: options.appKey, builtin: options.builtin });
  checkDesktopWidgets(app.desktopWidgets, `${p}desktopWidgets`, check);
  checkMobile(app.mobile, `${p}mobile`, check, app.commands);
  checkFileHandlers(app.fileHandlers, `${p}fileHandlers`, check, app.commands);
  checkThemes(app.themes, `${p}themes`, check);
  checkMascots(app.mascots, `${p}mascots`, check);
  checkSoundPacks(app.soundPacks, `${p}soundPacks`, check);
  checkActivation(app, `${p}activation`, check);
  checkIdleUnload(app, `${p}idleUnload`, check);
  checkBinaries(app, options.pkg, p, check);
  checkRuntimes(app, p, check, isSafeRelativePath);
  file(app.config, `${p}config`, false, [".json"]);
  if (Array.isArray(app.experimental) && app.experimental.length > 0 && !options.allowExperimental) {
    error(`${p}experimental`, "experimental", "plugins that use experimental interfaces only load in development mode or as built-in plugins");
  }
  strings(app.nodeApis, `${p}nodeApis`, (item) => typeof item === "string" && SPEC.test(item), "a Node module name");
  if (app.builtWith !== undefined && !isValidVersion(app.builtWith)) error(`${p}builtWith`, "semver", `${p}builtWith must be a version`);
  if (options.stage === "source") {
    for (const key of GENERATED_FIELDS) if (app[key] !== undefined) warn(`${p}${key}`, "generated", `${p}${key} is written by the build; the value here is replaced`);
  }
  check.unknown(app, APP_FIELDS, p);
}

export function validateManifest(pkg, options = {}) {
  const resolved = {
    appKey: options.appKey ?? DEFAULT_APP_KEY,
    officialScope: options.officialScope ?? DEFAULT_OFFICIAL_SCOPE,
    official: options.official ?? false,
    stage: options.stage ?? "built",
    appVersion: options.appVersion,
    allowExperimental: options.allowExperimental ?? true,
    categories: options.categories ?? DEFAULT_CATEGORIES,
    name: isObject(pkg) ? pkg.name : undefined,
    builtin: options.builtin === true,
    slotGrants: options.slotGrants,
    pkg,
  };
  const check = createChecker();
  if (!isObject(pkg)) {
    check.error("", "type", "package.json must be a JSON object");
    return { ok: false, errors: check.errors, warnings: check.warnings, manifest: null, app: null };
  }
  checkPackage(pkg, check, resolved);
  const app = pkg[resolved.appKey];
  if (!isObject(app)) check.error(resolved.appKey, "required", `${resolved.appKey} is required`);
  else checkApp(app, check, resolved);
  const ok = check.errors.length === 0;
  return { ok, errors: check.errors, warnings: check.warnings, manifest: ok ? pkg : null, app: ok ? app : null };
}
