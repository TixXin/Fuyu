import { BUILTIN, LEGACY_OWNERS, SlotError, canPluginOwnSlot, checkItemBasics, checkRule, mergeBaseRule, safeCopyItem, validateRecordForRule } from "./slot-rules.mjs";

export { BUILTIN, SlotError, sanitizeSlotProps, slotWindow } from "./slot-rules.mjs";

export const MAX_WAITING_PER_PLUGIN_SLOT = 16;
export const MAX_WAITING_PER_PLUGIN = 64;
export const MAX_WAITING_PER_SLOT = 64;
export const MAX_WAITING_SLOTS = 64;
export const MAX_WAITING_TOTAL = 256;

const explicitOrder = (item) => (Number.isFinite(item.order) ? item.order : undefined);
const compareIds = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

function present(stack) {
  const top = stack[stack.length - 1];
  let source = stack[0];
  let order = 0;
  for (let at = stack.length - 1; at >= 0; at -= 1) {
    if (stack[at].order !== undefined) { source = stack[at]; order = source.order; break; }
  }
  const { rankSeq: _rankSeq, __record: _record, ...visible } = top;
  return { ...visible, order, replaces: [...new Set(stack.slice(0, -1).map((entry) => entry.owner))], rank: { external: source.external, owner: source.owner, seq: source.rankSeq } };
}

function compareEntries(a, b) {
  return a.order - b.order || Number(a.rank.external) - Number(b.rank.external) || (a.rank.external ? compareIds(a.rank.owner, b.rank.owner) : 0) || a.rank.seq - b.rank.seq;
}

export function createSlots(definitions = {}, options = {}) {
  const baseRules = new Map(Object.entries(definitions).map(([name, rule]) => [name, Object.freeze(checkRule(name, rule))]));
  const rules = new Map(baseRules);
  const stacks = new Map();
  const waiting = new Map();
  const views = new Map();
  const listeners = new Set();
  const caps = {
    perPluginSlot: options.maxWaitingPerPluginSlot ?? MAX_WAITING_PER_PLUGIN_SLOT,
    perPlugin: options.maxWaitingPerPlugin ?? MAX_WAITING_PER_PLUGIN,
    perSlot: options.maxWaitingPerSlot ?? MAX_WAITING_PER_SLOT,
    slots: options.maxWaitingSlots ?? MAX_WAITING_SLOTS,
    total: options.maxWaitingTotal ?? MAX_WAITING_TOTAL,
  };
  const warn = typeof options.onWarn === "function" ? options.onWarn : (info) => console.warn(`[slots] ${info.message}`);
  const safeWarn = (info) => { try { warn(info); } catch {} };
  let off = new Set();
  let seq = 0;

  const viewKey = (name, group) => (group === undefined ? name : `${name}\n${group}`);
  const groupsOf = (rule, stack) => (rule.groupBy === undefined ? [] : stack.map((entry) => entry[rule.groupBy]));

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
    for (const listener of [...listeners]) {
      try { listener(name); } catch (error) { safeWarn({ code: "listener-error", slot: name, error, message: `slot listener for ${name} threw: ${String(error?.message ?? error)}` }); }
    }
  };

  const parkActiveToWaiting = (name) => {
    const bucket = stacks.get(name);
    if (!bucket || bucket.size === 0) { stacks.delete(name); return false; }
    const pool = waiting.get(name) ?? [];
    for (const stack of bucket.values()) {
      for (const entry of stack) {
        const rec = entry.__record;
        if (rec && !rec.disposed) {
          rec.entry = null;
          rec.bucketKey = null;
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
      prev.__record.bucketKey = null;
    }
    const rankSeq = prev ? prev.rankSeq : record.rankSeq;
    record.rankSeq = rankSeq;
    record.bucketKey = bucketKey;
    const cleanItem = safeCopyItem(item);
    const entry = { ...cleanItem, order: explicitOrder(cleanItem), owner, seq: record.seq, rankSeq, external, permissions, __record: record };
    record.entry = entry;
    if (own >= 0) stack[own] = entry;
    else stack.push(entry);
    bucket.set(bucketKey, stack);
    if (notify) changed(name, [...before, group]);
  };

  const replayWaiting = (name, activeRule) => {
    const pool = waiting.get(name);
    if (!pool || pool.length === 0) return;
    const remaining = [];
    for (const rec of [...pool].sort((a, b) => a.seq - b.seq)) {
      if (rec.disposed) continue;
      const problem = validateRecordForRule(name, activeRule, rec, stacks.get(name) ?? new Map());
      if (problem) {
        safeWarn({ code: problem.code, slot: name, owner: rec.owner, id: rec.item.id, message: problem.message });
        remaining.push(rec);
      } else mountRecord(name, activeRule, rec, false);
    }
    if (remaining.length > 0) waiting.set(name, remaining);
    else waiting.delete(name);
  };

  const undefineSlot = (name, owner, expectedRule) => {
    const current = rules.get(name);
    if (!current || (expectedRule && current !== expectedRule)) return false;
    const baseRule = baseRules.get(name);
    if ((baseRule && current === baseRule) || (owner !== undefined && current.owner && current.owner !== owner)) return false;
    if (!current.owner && owner !== undefined && owner !== BUILTIN) return false;
    parkActiveToWaiting(name);
    if (baseRule) {
      rules.set(name, baseRule);
      replayWaiting(name, baseRule);
    } else rules.delete(name);
    changed(name, null);
    return true;
  };

  const checkWaitingCap = (name, owner, id, pool) => {
    const slotCount = pool.filter((r) => !r.disposed).length;
    const ownerInSlot = pool.filter((r) => !r.disposed && r.owner === owner).length;
    let total = 0;
    let ownerTotal = 0;
    for (const list of waiting.values()) {
      for (const rec of list) if (!rec.disposed) { total += 1; if (rec.owner === owner) ownerTotal += 1; }
    }
    const reject = (message) => { safeWarn({ code: "waiting-limit", slot: name, owner, id, message }); throw new SlotError("too-many", message); };
    if (!waiting.has(name) && waiting.size >= caps.slots) reject(`waiting room already tracks ${caps.slots} undefined slots (rejected ${name})`);
    if (total >= caps.total) reject(`waiting room reached total capacity ${caps.total} (rejected ${owner} -> ${name})`);
    if (slotCount >= caps.perSlot) reject(`waiting room for ${name} reached capacity ${caps.perSlot}`);
    if (ownerTotal >= caps.perPlugin) reject(`${owner} reached per-plugin waiting limit ${caps.perPlugin}`);
    if (ownerInSlot >= caps.perPluginSlot) reject(`${owner} reached per-slot waiting limit ${caps.perPluginSlot} in ${name}`);
  };

  return Object.freeze({
    define(name, rule = {}) {
      const rawChecked = checkRule(name, rule);
      const official = rule.official === true;
      if (rawChecked.owner && rawChecked.owner !== BUILTIN && !canPluginOwnSlot(rawChecked.owner, name, official)) {
        throw new SlotError("forbidden", `${rawChecked.owner} cannot define slot "${name}"`);
      }
      const existing = rules.get(name);
      const baseRule = baseRules.get(name);
      const isLegacyOverlay = Boolean(baseRule && rawChecked.owner && official && LEGACY_OWNERS[name]?.includes(rawChecked.owner));
      if (baseRule && !isLegacyOverlay && rawChecked.owner && rawChecked.owner !== BUILTIN) {
        throw new SlotError("already-defined", `${name} is a built-in slot and cannot be overridden by ${rawChecked.owner}`);
      }
      if (existing && !baseRule) {
        if ((!existing.owner || existing.owner === BUILTIN) && rawChecked.owner && rawChecked.owner !== BUILTIN) throw new SlotError("already-defined", `${name} is already defined by host`);
        if (existing.owner && rawChecked.owner && existing.owner !== rawChecked.owner) throw new SlotError("already-defined", `${name} is already defined by ${existing.owner}`);
      }
      const checked = mergeBaseRule(baseRule, rawChecked);
      if (existing) parkActiveToWaiting(name);
      rules.set(name, checked);
      replayWaiting(name, checked);
      changed(name, null);
      return () => undefineSlot(name, checked.owner, checked);
    },
    undefine: (name, owner) => undefineSlot(name, owner, null),
    add(name, item, owner = BUILTIN, { external = owner !== BUILTIN, experimental = [], permissions = [] } = {}) {
      checkItemBasics(name, item, owner);
      const granted = Object.freeze(Array.isArray(permissions) ? permissions.filter((value) => typeof value === "string") : []);
      const exp = Array.isArray(experimental) ? experimental : [];
      const nextSeq = ++seq;
      const record = { name, item, owner, external: Boolean(external), experimental: exp, permissions: granted, seq: nextSeq, rankSeq: nextSeq, entry: null, bucketKey: null, disposed: false };
      const rule = rules.get(name);
      if (!rule) {
        const pool = waiting.get(name) ?? [];
        const prevIdx = pool.findIndex((other) => !other.disposed && other.owner === owner && other.item.id === item.id);
        if (prevIdx >= 0) {
          record.rankSeq = pool[prevIdx].rankSeq;
          pool[prevIdx].disposed = true;
          pool[prevIdx] = record;
        } else {
          checkWaitingCap(name, owner, item.id, pool);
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
        const bucketKey = record.bucketKey ?? (currentRule?.keyByOwner === true ? `${owner}\0${item.id}` : item.id);
        const stack = bucket?.get(bucketKey);
        if (stack && record.entry) {
          const at = stack.indexOf(record.entry);
          record.entry = null;
          record.bucketKey = null;
          if (at >= 0) {
            stack.splice(at, 1);
            if (stack.length === 0 && bucket.get(bucketKey) === stack) bucket.delete(bucketKey);
            if (currentRule) changed(name, [currentRule.groupBy === undefined ? undefined : item[currentRule.groupBy], ...groupsOf(currentRule, stack)]);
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
    names: (surface) => (surface === undefined ? [...rules.keys()] : [...rules.entries()].filter(([, rule]) => rule.surface === surface).map(([name]) => name)),
    rule: (name) => rules.get(name),
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  });
}
