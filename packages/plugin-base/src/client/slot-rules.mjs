const DEFAULT_RULES = { kind: "list", max: Infinity, perPlugin: 4 };
const SLOT_NAME = /^[a-z][a-z0-9-]*(?:\.[a-z][a-z0-9-]*)*\/v[1-9]\d*$/;
const SURFACE_NAME = /^[a-z][a-z0-9-]{0,63}$/;
const ALLOWED_ACCEPTS = new Set(["view", "react"]);
const FORBIDDEN_PROPS = new Set(["__proto__", "constructor", "prototype"]);
const RESERVED_HOST_SCOPES = new Set(["settings", "island", "plugin-window", "desktop", "side-dock", "clipboard", "tray-menu", "builtin"]);
export const LEGACY_OWNERS = { "desktop.widget/v1": ["@fuyu/base-desktop-widgets"], "side-dock.action/v1": ["@fuyu/base-side-dock"] };
const EMPTY_PROPS = Object.freeze({});

export const BUILTIN = "builtin";

export class SlotError extends Error {
  constructor(code, message) { super(message); this.name = "SlotError"; this.code = code; }
}

export const slotWindow = (name) => (typeof name === "string" && SLOT_NAME.test(name) ? name.slice(0, name.search(/[./]/)) : null);

export function sanitizeSlotProps(source, allowlist) {
  if (!Array.isArray(allowlist) || source === null || typeof source !== "object" || Array.isArray(source)) return EMPTY_PROPS;
  const out = {};
  for (const key of allowlist) {
    if (typeof key === "string" && !FORBIDDEN_PROPS.has(key) && Object.hasOwn(source, key) && source[key] !== undefined) out[key] = source[key];
  }
  return out;
}

export function canPluginOwnSlot(owner, name, official) {
  if (!owner || owner === BUILTIN || (official && Array.isArray(LEGACY_OWNERS[name]) && LEGACY_OWNERS[name].includes(owner))) return true;
  const slash = name.indexOf("/");
  const dot = name.indexOf(".");
  const slotScope = dot > 0 && dot < slash ? name.slice(0, dot) : null;
  const match = slotScope && !RESERVED_HOST_SCOPES.has(slotScope) ? /^@([a-z][a-z0-9-]*)\/[^/]+$/.exec(owner) : null;
  if (!match) return false;
  return !RESERVED_HOST_SCOPES.has(match[1]) && !(match[1] === "fuyu" && !official) && match[1] === slotScope;
}

export function checkRule(name, rule) {
  if (typeof name !== "string" || !SLOT_NAME.test(name)) throw new SlotError("bad-name", `a slot name is lowercase words joined by dots and ends with its version, like island.page/v1: ${String(name)}`);
  const { official: _official, ...restRule } = rule;
  const merged = { ...DEFAULT_RULES, ...restRule };
  if (merged.kind !== "list" && merged.kind !== "single") throw new SlotError("bad-rule", `${name} has an unknown kind: ${String(merged.kind)}`);
  if (merged.groupBy !== undefined && (typeof merged.groupBy !== "string" || !merged.groupBy || merged.kind !== "list")) throw new SlotError("bad-rule", `${name} can only group a list slot, by a field name`);
  if (!(merged.max >= 1) || !(merged.perPlugin >= 1)) throw new SlotError("bad-rule", `${name} needs a max and a perPlugin of at least 1`);
  const surface = rule.surface === undefined ? slotWindow(name) : rule.surface;
  if (surface !== null && (typeof surface !== "string" || !SURFACE_NAME.test(surface))) throw new SlotError("bad-rule", `${name} has an invalid surface: ${String(surface)}`);
  if (rule.owner !== undefined && rule.owner !== null && (typeof rule.owner !== "string" || !rule.owner)) throw new SlotError("bad-rule", `${name} owner must be a non-empty plugin id`);
  if (rule.accepts !== undefined && (!Array.isArray(rule.accepts) || rule.accepts.length === 0 || !rule.accepts.every((mode) => ALLOWED_ACCEPTS.has(mode)))) throw new SlotError("bad-rule", `${name} accepts must list "view" and/or "react"`);
  if (rule.props !== undefined && rule.props !== null && (!Array.isArray(rule.props) || !rule.props.every((prop) => typeof prop === "string"))) throw new SlotError("bad-rule", `${name} props allowlist must be a list of property names`);
  if (rule.permission !== undefined && rule.permission !== null && (typeof rule.permission !== "string" || !rule.permission)) throw new SlotError("bad-rule", `${name} permission must be null or a permission string`);
  const keyByOwner = rule.keyByOwner === undefined ? Boolean(rule.owner && rule.owner !== BUILTIN) : Boolean(rule.keyByOwner);
  return {
    ...merged,
    surface,
    ...(rule.owner ? { owner: rule.owner } : {}),
    ...(keyByOwner ? { keyByOwner: true } : {}),
    ...(Array.isArray(rule.protectedIds) ? { protectedIds: Object.freeze([...rule.protectedIds]) } : {}),
    ...(Array.isArray(rule.accepts) ? { accepts: Object.freeze([...new Set(rule.accepts)]) } : {}),
    ...(Array.isArray(rule.props) ? { props: Object.freeze(rule.props.filter((prop) => !FORBIDDEN_PROPS.has(prop))) } : {}),
    ...(rule.permission !== undefined ? { permission: rule.permission } : {}),
  };
}

export function mergeBaseRule(base, next) {
  if (!base) return Object.freeze(next);
  const protectedIds = [...new Set([...(base.protectedIds ?? []), ...(next.protectedIds ?? [])])];
  return Object.freeze({
    ...next,
    ...(base.builtinOnly || next.builtinOnly ? { builtinOnly: true } : {}),
    ...(base.experimental || next.experimental ? { experimental: true } : {}),
    ...(base.keyByOwner || next.keyByOwner ? { keyByOwner: true } : {}),
    ...(protectedIds.length > 0 ? { protectedIds: Object.freeze(protectedIds) } : {}),
  });
}

const hasRenderableComponent = (v) => typeof v === "function" || (typeof v === "object" && v !== null);
const hasDeclarativeView = (v) => typeof v === "object" && v !== null && !Array.isArray(v);

export function checkItemBasics(name, item, owner) {
  if (typeof name !== "string" || !SLOT_NAME.test(name)) throw new SlotError("bad-name", `a slot name is lowercase words joined by dots and ends with its version, like island.page/v1: ${String(name)}`);
  if (typeof owner !== "string" || !owner) throw new SlotError("bad-item", `an item in ${name} needs an owner`);
  if (typeof item?.id !== "string" || !item.id) throw new SlotError("bad-item", `an item in ${name} needs an id`);
  if (!hasRenderableComponent(item.component) && !hasDeclarativeView(item.view)) throw new SlotError("bad-item", `${item.id} in ${name} has no component`);
}

export function validateRecordForRule(name, rule, record, bucket) {
  const { item, owner, external, experimental, permissions } = record;
  const group = rule.groupBy === undefined ? undefined : item[rule.groupBy];
  if (rule.groupBy !== undefined && (typeof group !== "string" || !group)) return new SlotError("bad-item", `${item.id} in ${name} needs a ${rule.groupBy}`);
  if (Array.isArray(rule.accepts)) {
    const isReact = hasRenderableComponent(item.component);
    const isView = hasDeclarativeView(item.view);
    if ((isReact && !isView && !rule.accepts.includes("react")) || (isView && !isReact && !rule.accepts.includes("view"))) {
      return new SlotError("forbidden", `${name} only accepts ${rule.accepts.join(", ")}`);
    }
  }
  if (external && rule.builtinOnly === true) {
    return new SlotError("forbidden", `${name} only takes the app's built-in plugins${name.startsWith("island.") ? '; use the "island.surface/v1" service instead' : ""}`);
  }
  if (external && rule.experimental === true && !experimental.includes(name)) {
    return new SlotError("forbidden", `${name} is experimental; add "${name}" to fuyu.experimental in package.json to use it`);
  }
  if (external && Array.isArray(rule.protectedIds) && rule.protectedIds.includes(item.id)) {
    return new SlotError("forbidden", `${item.id} in ${name} is protected and cannot be replaced by a plugin`);
  }
  if (external && typeof rule.permission === "string" && rule.permission && !permissions.includes(rule.permission)) {
    return new SlotError("forbidden", `${name} requires "${rule.permission}" in fuyu.permissions`);
  }
  if (external) {
    let mine = 0;
    const targetKey = rule.keyByOwner === true ? `${owner}\0${item.id}` : item.id;
    for (const [id, stack] of bucket) {
      if (id !== targetKey) mine += stack.filter((entry) => entry.owner === owner && (group === undefined || entry[rule.groupBy] === group)).length;
    }
    if (mine >= rule.perPlugin) return new SlotError("too-many", `${owner} already has ${rule.perPlugin} items in ${name}${group === undefined ? "" : ` under ${group}`}`);
  }
  return null;
}

export function safeCopyItem(item) {
  const out = {};
  let keys = [];
  try { keys = Object.keys(item); } catch { return out; }
  for (const key of keys) if (!FORBIDDEN_PROPS.has(key)) { try { out[key] = item[key]; } catch {} }
  return out;
}
