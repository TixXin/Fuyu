export const SERVICE_NAME = /^[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*)*\/v[1-9][0-9]{0,3}$/;
export const RESERVED_HOST_SCOPES = Object.freeze([
  "settings",
  "island",
  "plugin-window",
  "desktop",
  "side-dock",
  "clipboard",
  "tray-menu",
  "builtin",
]);
const RESERVED_HOST_SCOPE_SET = new Set(RESERVED_HOST_SCOPES);

export const BUILTIN_SLOT_NAMES = Object.freeze([
  "island.page/v1",
  "island.header/v1",
  "island.collapsed/v1",
  "island.collapsed-center/v1",
  "island.widget/v1",
  "desktop.widget/v1",
  "island.alert/v1",
  "island.notice/v1",
  "island.line/v1",
  "island.side/v1",
  "island.overlay/v1",
  "island.runner/v1",
  "island.dev/v1",
  "side-dock.action/v1",
  "settings.category/v1",
  "settings.section/v1",
  "settings.runner/v1",
  "settings.layout/v1",
  "plugin-window.view/v1",
  "tray-menu.card/v1",
]);
const BUILTIN_SLOT_SET = new Set(BUILTIN_SLOT_NAMES);

export const LEGACY_SLOT_OWNERS = Object.freeze({
  "desktop.widget/v1": Object.freeze(["@fuyu/base-desktop-widgets"]),
  "side-dock.action/v1": Object.freeze(["@fuyu/base-side-dock"]),
});

const PART_SOURCE = "[a-z0-9](?:[a-z0-9._-]{0,125}[a-z0-9_-])?";
const PART = new RegExp(`^${PART_SOURCE}$`);
export const SCOPED_PLUGIN_NAME = new RegExp(`^@${PART_SOURCE}/${PART_SOURCE}$`);
export const MAX_PLUGIN_NAME_LENGTH = 214;
const OWNER = /^[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?$/;
const SHORTHAND = /^(?:(github|gitlab|bitbucket):)?([^/:@\s]+)\/([^/\s#]+?)(?:\.git)?(?:#.*)?$/;
const HOSTS = { github: "github.com", gitlab: "gitlab.com", bitbucket: "bitbucket.org" };

export function isReservedHostScope(scope) {
  if (typeof scope !== "string" || !scope) return false;
  const normalized = scope.toLowerCase();
  const head = normalized.split(".")[0];
  return RESERVED_HOST_SCOPE_SET.has(normalized) || RESERVED_HOST_SCOPE_SET.has(head);
}

export function slotScopeOf(name) {
  if (typeof name !== "string" || !SERVICE_NAME.test(name)) return null;
  const slash = name.indexOf("/");
  const dot = name.indexOf(".");
  return dot > 0 && dot < slash ? name.slice(0, dot) : null;
}

export function parsePluginName(name) {
  if (typeof name !== "string" || name.length > MAX_PLUGIN_NAME_LENGTH) return null;
  const match = /^@([^/]+)\/([^/]+)$/.exec(name);
  if (!match) return PART.test(name) ? { scope: null, name } : null;
  return PART.test(match[1]) && PART.test(match[2]) ? { scope: match[1], name: match[2] } : null;
}

export function serviceScope(pluginName) {
  const scope = parsePluginName(pluginName)?.scope;
  return scope && /^[a-z][a-z0-9-]*$/.test(scope) ? scope : null;
}

export function ownsService(pluginName, service) {
  const scope = serviceScope(pluginName);
  return Boolean(scope) && typeof service === "string" && SERVICE_NAME.test(service) && service.startsWith(`${scope}.`);
}

export function canDeclareSlotPoint(pluginName, slotName, options = {}) {
  if (options.builtin === true) return true;
  if (typeof slotName !== "string" || !SERVICE_NAME.test(slotName)) return false;
  if (options.official === true && typeof pluginName === "string") {
    const grants = options.slotGrants && typeof options.slotGrants === "object" && !Array.isArray(options.slotGrants)
      ? options.slotGrants
      : LEGACY_SLOT_OWNERS;
    const allowed = grants[slotName];
    if (Array.isArray(allowed) && allowed.includes(pluginName)) return true;
  }
  if (BUILTIN_SLOT_SET.has(slotName)) return false;
  const slotScope = slotScopeOf(slotName);
  if (!slotScope || isReservedHostScope(slotScope)) return false;
  const pluginScope = serviceScope(pluginName);
  if (!pluginScope || isReservedHostScope(pluginScope)) return false;
  const officialScope = typeof options.officialScope === "string" ? options.officialScope.toLowerCase() : "fuyu";
  if (pluginScope === officialScope && options.official !== true) return false;
  return slotScope === pluginScope;
}

export function parseRepository(repository) {
  const text = typeof repository === "string" ? repository : repository && typeof repository === "object" ? repository.url : null;
  if (typeof text !== "string" || text.trim() === "") return null;
  const value = text.trim();
  const short = SHORTHAND.exec(value);
  if (short && !value.includes("://")) {
    return OWNER.test(short[2]) ? { host: HOSTS[short[1] ?? "github"], owner: short[2], repo: short[3] } : null;
  }
  const scp = /^git@([^:]+):([^/]+)\/(.+?)(?:\.git)?\/?$/.exec(value);
  if (scp) return OWNER.test(scp[2]) ? { host: scp[1].toLowerCase(), owner: scp[2], repo: scp[3] } : null;
  let url;
  try {
    url = new URL(value.replace(/^git\+/, ""));
  } catch {
    return null;
  }
  if (!["https:", "http:", "git:", "ssh:"].includes(url.protocol)) return null;
  const [owner, repo] = url.pathname.replace(/^\/+|\/+$/g, "").replace(/\.git$/, "").split("/");
  if (!owner || !repo || !OWNER.test(owner)) return null;
  return { host: url.hostname.toLowerCase(), owner, repo };
}

export function checkPluginName(name, repository, { officialScope = "fuyu", official = false, builtin = false } = {}) {
  if (builtin) return null;
  const parsed = parsePluginName(name);
  if (!parsed) return { code: "name", message: `"${name}" is not a valid package name: lowercase letters, digits, "-", "." and "_", not ending in ".", at most 127 characters on each side of the "/"` };
  if (!parsed.scope) return { code: "name-unscoped", message: `"${name}" has no scope: name it @<repository owner>/${parsed.name}` };
  const scope = parsed.scope.toLowerCase();
  if (scope === officialScope.toLowerCase()) {
    return official ? null : { code: "name-reserved", message: `@${officialScope}/* is reserved for official plugins` };
  }
  if (isReservedHostScope(scope)) {
    return { code: "name-reserved", message: `@${parsed.scope}/* is reserved for Fuyu host surfaces` };
  }
  const repo = parseRepository(repository);
  if (!repo) return null;
  if (repo.owner.toLowerCase() !== scope) {
    return { code: "name-owner", message: `the scope @${parsed.scope} must be the repository owner (${repo.owner})` };
  }
  return null;
}
