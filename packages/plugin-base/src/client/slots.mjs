const DEFAULT_RULES = { kind: "list", max: Infinity, perPlugin: 4 };
const SLOT_NAME = /^[a-z][a-z0-9-]*(?:\.[a-z][a-z0-9-]*)*\/v[1-9]\d*$/;
const SURFACE_NAME = /^[a-z][a-z0-9-]{0,63}$/;
const ALLOWED_ACCEPTS = new Set(["view", "react"]);
const FORBIDDEN_PROPS = new Set(["__proto__", "constructor", "prototype"]);
const EMPTY_PROPS = Object.freeze({});

export const BUILTIN = "builtin";

export class SlotError extends Error {
  constructor(code, message) {
    super(message);
    this.name = "SlotError";
    this.code = code;
  }
}

export function slotWindow(name) {
  return typeof name === "string" && SLOT_NAME.test(name) ? name.slice(0, name.search(/[./]/)) : null;
}

export function sanitizeSlotProps(source, allowlist) {
  if (!Array.isArray(allowlist) || source === null || typeof source !== "object" || Array.isArray(source)) {
    return EMPTY_PROPS;
  }
  const out = {};
  for (const key of allowlist) {
    if (typeof key !== "string" || FORBIDDEN_PROPS.has(key)) continue;
    if (Object.hasOwn(source, key) && source[key] !== undefined) {
      out[key] = source[key];
    }
  }
  return out;
}

function checkRule(name, rule) {
  if (typeof name !== "string" || !SLOT_NAME.test(name)) throw new SlotError("bad-name", `a slot name is lowercase words joined by dots and ends with its version, like island.page/v1: ${String(name)}`);
  const merged = { ...DEFAULT_RULES, ...rule };
  if (merged.kind !== "list" && merged.kind !== "single") throw new SlotError("bad-rule", `${name} has an unknown kind: ${String(merged.kind)}`);
  if (merged.groupBy !== undefined && (typeof merged.groupBy !== "string" || !merged.groupBy || merged.kind !== "list")) throw new SlotError("bad-rule", `${name} can only group a list slot, by a field name`);
  if (!(merged.max >= 1) || !(merged.perPlugin >= 1)) throw new SlotError("bad-rule", `${name} needs a max and a perPlugin of at least 1`);
  const surface = rule.surface === undefined ? slotWindow(name) : rule.surface;
  if (surface !== null && (typeof surface !== "string" || !SURFACE_NAME.test(surface))) throw new SlotError("bad-rule", `${name} has an invalid surface: ${String(surface)}`);
  if (rule.owner !== undefined && rule.owner !== null && (typeof rule.owner !== "string" || !rule.owner)) throw new SlotError("bad-rule", `${name} owner must be a non-empty plugin id`);
  if (rule.accepts !== undefined && (!Array.isArray(rule.accepts) || rule.accepts.length === 0 || !rule.accepts.every((mode) => ALLOWED_ACCEPTS.has(mode)))) {
    throw new SlotError("bad-rule", `${name} accepts must list "view" and/or "react"`);
  }
  if (rule.props !== undefined && rule.props !== null && (!Array.isArray(rule.props) || !rule.props.every((prop) => typeof prop === "string"))) {
    throw new SlotError("bad-rule", `${name} props allowlist must be a list of property names`);
  }
  if (rule.permission !== undefined && rule.permission !== null && (typeof rule.permission !== "string" || !rule.permission)) {
    throw new SlotError("bad-rule", `${name} permission must be null or a permission string`);
  }
  return {
    ...merged,
    surface,
    ...(rule.owner ? { owner: rule.owner } : {}),
    ...(Array.isArray(rule.accepts) ? { accepts: Object.freeze([...new Set(rule.accepts)]) } : {}),
    ...(Array.isArray(rule.props) ? { props: Object.freeze(rule.props.filter((prop) => !FORBIDDEN_PROPS.has(prop))) } : {}),
    ...(rule.permission !== undefined ? { permission: rule.permission } : {}),
  };
}

function hasRenderableComponent(value) {
  return typeof value === "function" || (typeof value === "object" && value !== null);
}

function hasDeclarativeView(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function checkItemBasics(name, item, owner) {
  if (typeof name !== "string" || !SLOT_NAME.test(name)) throw new SlotError("bad-name", `a slot name is lowercase words joined by dots and ends with its version, like island.page/v1: ${String(name)}`);
  if (typeof owner !== "string" || !owner) throw new SlotError("bad-item", `an item in ${name} needs an owner`);
  if (typeof item?.id !== "string" || !item.id) throw new SlotError("bad-item", `an item in ${name} needs an id`);
  if (!hasRenderableComponent(item.component) && !hasDeclarativeView(item.view)) throw new SlotError("bad-item", `${item.id} in ${name} has no component`);
}

function validateRecordForRule(name, rule, record, bucket) {
  const { item, owner, external, experimental, permissions } = record;
  const group = rule.groupBy === undefined ? undefined : item[rule.groupBy];
  if (rule.groupBy !== undefined && (typeof group !== "string" || !group)) {
    return new SlotError("bad-item", `${item.id} in ${name} needs a ${rule.groupBy}`);
  }
  if (Array.isArray(rule.accepts)) {
    const isReact = hasRenderableComponent(item.component);
    const isView = hasDeclarativeView(item.view);
    if (isReact && !isView && !rule.accepts.includes("react")) {
      return new SlotError("forbidden", `${name} only accepts ${rule.accepts.join(", ")}`);
    }
    if (isView && !isReact && !rule.accepts.includes("view")) {
      return new SlotError("forbidden", `${name} only accepts ${rule.accepts.join(", ")}`);
    }
  }
  if (external && rule.builtinOnly === true) {
    const hint = name.startsWith("island.") ? '; use the "island.surface/v1" service instead' : "";
    return new SlotError("forbidden", `${name} only takes the app's built-in plugins${hint}`);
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
      if (id !== targetKey) {
        mine += stack.filter((entry) => entry.owner === owner && (group === undefined || entry[rule.groupBy] === group)).length;
      }
    }
    if (mine >= rule.perPlugin) {
      return new SlotError("too-many", `${owner} already has ${rule.perPlugin} items in ${name}${group === undefined ? "" : ` under ${group}`}`);
    }
  }
  return null;
}

const explicitOrder = (item) => (Number.isFinite(item.order) ? item.order : undefined);
const compareIds = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

function present(stack) {
  const top = stack[stack.length - 1];
  let source = stack[0];
  let order = 0;
  for (let at = stack.length - 1; at >= 0; at -= 1) {
    if (stack[at].order !== undefined) {
      source = stack[at];
      order = source.order;
      break;
    }
  }
  const { rankSeq: _rankSeq, __record: _record, ...visible } = top;
  return {
    ...visible,
    order,
    replaces: [...new Set(stack.slice(0, -1).map((entry) => entry.owner))],
    rank: { external: source.external, owner: source.owner, seq: source.rankSeq },
  };
}

function compareEntries(a, b) {
  return (
    a.order - b.order
    || Number(a.rank.external) - Number(b.rank.external)
    || (a.rank.external ? compareIds(a.rank.owner, b.rank.owner) : 0)
    || a.rank.seq - b.rank.seq
  );
}

export function createSlots(definitions = {}) {
  const rules = new Map(Object.entries(definitions).map(([name, rule]) => [name, checkRule(name, rule)]));
  const stacks = new Map();
  const waiting = new Map();
  const views = new Map();
  const listeners = new Set();
  let off = new Set();
  let seq = 0;

  const viewKey = (name, group) => (group === undefined ? name : `${name}\n${group}`);

  const view = (name, group) => {
    const key = viewKey(name, group);
    if (!views.has(key)) {
      const rule = rules.get(name);
      if (!rule || (rule.owner && off.has(rule.owner))) {
        views.set(key, []);
      } else {
        const all = [...(stacks.get(name)?.values() ?? [])]
          .map((stack) => (off.size === 0 ? stack : stack.filter((entry) => !off.has(entry.owner))))
          .filter((stack) => stack.length > 0)
          .map(present)
          .filter((entry) => group === undefined || entry[rule.groupBy] === group)
          .sort(compareEntries)
          .map(({ rank, ...entry }) => entry);
        views.set(key, rule.kind === "single" ? all.slice(-1) : all.slice(0, rule.max));
      }
    }
    return views.get(key);
  };

  const changed = (name, groups) => {
    if (groups === null) {
      for (const key of [...views.keys()]) if (key === name || key.startsWith(`${name}\n`)) views.delete(key);
    } else {
      views.delete(name);
      for (const group of groups) views.delete(viewKey(name, group));
    }
    for (const listener of listeners) listener(name);
  };

  const groupsOf = (rule, stack) => (rule.groupBy === undefined ? [] : stack.map((entry) => entry[rule.groupBy]));

  const parkActiveToWaiting = (name) => {
    const bucket = stacks.get(name);
    if (!bucket || bucket.size === 0) {
      stacks.delete(name);
      return false;
    }
    const pool = waiting.get(name) ?? [];
    for (const stack of bucket.values()) {
      for (const entry of stack) {
        const rec = entry.__record;
        if (rec && !rec.disposed) {
          rec.entry = null;
          if (!pool.includes(rec)) pool.push(rec);
        }
      }
    }
    pool.sort((a, b) => a.seq - b.seq);
    if (pool.length > 0) waiting.set(name, pool);
    stacks.delete(name);
    return true;
  };

  const mountRecord = (name, rule, record, notify) => {
    const bucket = stacks.get(name) ?? new Map();
    stacks.set(name, bucket);
    const { item, owner, external, permissions } = record;
    const bucketKey = rule.keyByOwner === true ? `${owner}\0${item.id}` : item.id;
    const group = rule.groupBy === undefined ? undefined : item[rule.groupBy];
    const stack = bucket.get(bucketKey) ?? [];
    const before = groupsOf(rule, stack);
    const own = stack.findIndex((other) => other.owner === owner);
    const prev = own >= 0 ? stack[own] : null;
    if (prev?.__record && prev.__record !== record) {
      prev.__record.disposed = true;
      prev.__record.entry = null;
    }
    const rankSeq = prev ? prev.rankSeq : record.rankSeq;
    record.rankSeq = rankSeq;
    const entry = {
      ...item,
      order: explicitOrder(item),
      owner,
      seq: record.seq,
      rankSeq,
      external,
      permissions,
      __record: record,
    };
    record.entry = entry;
    if (own >= 0) stack[own] = entry;
    else stack.push(entry);
    bucket.set(bucketKey, stack);
    if (notify) changed(name, [...before, group]);
  };

  const undefineSlot = (name, owner, expectedRule) => {
    const current = rules.get(name);
    if (!current) return false;
    if (expectedRule && current !== expectedRule) return false;
    if (owner !== undefined && current.owner && current.owner !== owner) return false;
    rules.delete(name);
    parkActiveToWaiting(name);
    changed(name, null);
    return true;
  };

  return {
    define(name, rule = {}) {
      const checked = checkRule(name, rule);
      const existing = rules.get(name);
      if (existing && existing.owner && checked.owner && existing.owner !== checked.owner && existing.owner !== BUILTIN) {
        throw new SlotError("already-defined", `${name} is already defined by ${existing.owner}`);
      }
      if (existing) parkActiveToWaiting(name);
      rules.set(name, checked);
      const pool = waiting.get(name);
      if (pool && pool.length > 0) {
        const remaining = [];
        for (const rec of [...pool].sort((a, b) => a.seq - b.seq)) {
          if (rec.disposed) continue;
          const problem = validateRecordForRule(name, checked, rec, stacks.get(name) ?? new Map());
          if (problem) remaining.push(rec);
          else mountRecord(name, checked, rec, false);
        }
        if (remaining.length > 0) waiting.set(name, remaining);
        else waiting.delete(name);
      }
      changed(name, null);
      return () => {
        undefineSlot(name, checked.owner, checked);
      };
    },
    undefine(name, owner) {
      return undefineSlot(name, owner, null);
    },
    add(name, item, owner = BUILTIN, { external = owner !== BUILTIN, experimental = [], permissions = [] } = {}) {
      checkItemBasics(name, item, owner);
      const granted = Object.freeze(Array.isArray(permissions) ? permissions.filter((value) => typeof value === "string") : []);
      const exp = Array.isArray(experimental) ? experimental : [];
      const nextSeq = ++seq;
      const record = {
        name,
        item,
        owner,
        external: Boolean(external),
        experimental: exp,
        permissions: granted,
        seq: nextSeq,
        rankSeq: nextSeq,
        entry: null,
        disposed: false,
      };
      const rule = rules.get(name);
      if (!rule) {
        const pool = waiting.get(name) ?? [];
        const prevIdx = pool.findIndex((other) => !other.disposed && other.owner === owner && other.item.id === item.id);
        if (prevIdx >= 0) {
          record.rankSeq = pool[prevIdx].rankSeq;
          pool[prevIdx].disposed = true;
          pool[prevIdx] = record;
        } else {
          pool.push(record);
        }
        waiting.set(name, pool);
      } else {
        const bucket = stacks.get(name) ?? new Map();
        const problem = validateRecordForRule(name, rule, record, bucket);
        if (problem) throw problem;
        mountRecord(name, rule, record, true);
      }
      return () => {
        if (record.disposed) return;
        record.disposed = true;
        const pool = waiting.get(name);
        if (pool) {
          const idx = pool.indexOf(record);
          if (idx >= 0) pool.splice(idx, 1);
          if (pool.length === 0) waiting.delete(name);
        }
        const currentRule = rules.get(name);
        const bucket = stacks.get(name);
        const bucketKey = currentRule?.keyByOwner === true ? `${owner}\0${item.id}` : item.id;
        const stack = bucket?.get(bucketKey);
        if (stack && record.entry) {
          const at = stack.indexOf(record.entry);
          record.entry = null;
          if (at >= 0) {
            stack.splice(at, 1);
            if (stack.length === 0 && bucket.get(bucketKey) === stack) bucket.delete(bucketKey);
            if (currentRule) {
              const group = currentRule.groupBy === undefined ? undefined : item[currentRule.groupBy];
              changed(name, [group, ...groupsOf(currentRule, stack)]);
            }
          }
        }
      };
    },
    items: view,
    setDisabledOwners(owners) {
      const next = new Set(owners);
      if (next.size === off.size && [...next].every((owner) => off.has(owner))) return;
      off = next;
      for (const name of rules.keys()) changed(name, null);
    },
    disabledOwners: () => [...off],
    names: (surface) =>
      surface === undefined
        ? [...rules.keys()]
        : [...rules.entries()].filter(([, rule]) => rule.surface === surface).map(([name]) => name),
    rule: (name) => rules.get(name),
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}
