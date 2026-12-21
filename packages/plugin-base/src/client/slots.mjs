import { BUILTIN, SlotError, canPluginOwnSlot, checkItemBasics, checkRule, isLegacySlotOwner, mergeBaseRule, safeCopyItem, validateRecordForRule } from "./slot-rules.mjs";
import { waitingCaps, waitingLimitProblem } from "./slot-waiting.mjs";

export { BUILTIN, SlotError, sanitizeSlotProps, slotWindow } from "./slot-rules.mjs";
export { MAX_WAITING_PER_PLUGIN, MAX_WAITING_PER_PLUGIN_SLOT, MAX_WAITING_SHARE, MAX_WAITING_SLOTS_PER_PLUGIN, MAX_WAITING_TOTAL } from "./slot-waiting.mjs";

const MAX_DEFINITIONS_PER_SLOT = 16;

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
  const defined = new Map();
  const caps = waitingCaps(options);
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
    const entry = { ...item, order: explicitOrder(item), owner, seq: record.seq, rankSeq, external, permissions, __record: record };
    record.entry = entry;
    if (own >= 0) stack[own] = entry;
    else stack.push(entry);
    bucket.set(bucketKey, stack);
    if (notify) changed(name, [...before, group]);
  };

  const reject = (record, problem, dropped) => {
    safeWarn({ code: problem.code, slot: record.name, owner: record.owner, id: record.item.id, dropped, message: problem.message });
    if (!record.onReject) return;
    try { record.onReject(problem, Object.freeze({ slot: record.name, id: record.item.id, dropped })); } catch {}
  };

  const replayWaiting = (name, activeRule) => {
    const pool = waiting.get(name);
    if (!pool || pool.length === 0) return;
    const remaining = [];
    for (const rec of [...pool].sort((a, b) => a.seq - b.seq)) {
      if (rec.disposed) continue;
      let problem = null;
      try {
        problem = validateRecordForRule(name, activeRule, rec, stacks.get(name) ?? new Map());
        if (!problem) mountRecord(name, activeRule, rec, false);
      } catch (error) {
        problem = error instanceof SlotError ? error : new SlotError("bad-item", `${rec.item.id} in ${name} could not be added: ${String(error?.message ?? error)}`);
      }
      if (!problem) continue;
      const dropped = problem.code !== "too-many";
      if (dropped) rec.disposed = true;
      else remaining.push(rec);
      reject(rec, problem, dropped);
    }
    if (remaining.length > 0) waiting.set(name, remaining);
    else waiting.delete(name);
  };

  const activate = (name, rule) => {
    const current = rules.get(name);
    if (current === rule) return;
    if (current) parkActiveToWaiting(name);
    if (rule) {
      rules.set(name, rule);
      replayWaiting(name, rule);
    } else rules.delete(name);
    changed(name, null);
  };

  const undefineSlot = (name, owner, expectedRule) => {
    const stack = defined.get(name);
    if (!stack) return false;
    const matches = (rule) => (expectedRule ? rule === expectedRule : owner === undefined || (rule.owner ? rule.owner === owner : owner === BUILTIN));
    const kept = stack.filter((rule) => !matches(rule));
    if (kept.length === stack.length) return false;
    if (kept.length > 0) defined.set(name, kept);
    else defined.delete(name);
    activate(name, kept[kept.length - 1] ?? baseRules.get(name));
    return true;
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
      const isLegacyOverlay = Boolean(baseRule && rawChecked.owner && official && isLegacySlotOwner(rawChecked.owner, name));
      if (baseRule && !isLegacyOverlay && rawChecked.owner && rawChecked.owner !== BUILTIN) {
        throw new SlotError("already-defined", `${name} is a built-in slot and cannot be overridden by ${rawChecked.owner}`);
      }
      if (existing && existing !== baseRule) {
        if ((!existing.owner || existing.owner === BUILTIN) && rawChecked.owner && rawChecked.owner !== BUILTIN) throw new SlotError("already-defined", `${name} is already defined by host`);
        if (existing.owner && rawChecked.owner && existing.owner !== rawChecked.owner) throw new SlotError("already-defined", `${name} is already defined by ${existing.owner}`);
      }
      const checked = mergeBaseRule(baseRule, rawChecked);
      const stack = [...(defined.get(name) ?? []), checked].slice(-MAX_DEFINITIONS_PER_SLOT);
      defined.set(name, stack);
      activate(name, checked);
      return () => undefineSlot(name, checked.owner, checked);
    },
    undefine: (name, owner) => undefineSlot(name, owner, null),
    add(name, rawItem, owner = BUILTIN, { external = owner !== BUILTIN, experimental = [], permissions = [], onReject = null } = {}) {
      const item = safeCopyItem(rawItem);
      checkItemBasics(name, item, owner);
      const granted = Object.freeze(Array.isArray(permissions) ? permissions.filter((value) => typeof value === "string") : []);
      const exp = Array.isArray(experimental) ? experimental : [];
      const nextSeq = ++seq;
      const record = { name, item, owner, external: Boolean(external), experimental: exp, permissions: granted, onReject: typeof onReject === "function" ? onReject : null, seq: nextSeq, rankSeq: nextSeq, entry: null, bucketKey: null, disposed: false };
      const rule = rules.get(name);
      if (!rule) {
        const pool = waiting.get(name) ?? [];
        const prevIdx = pool.findIndex((other) => !other.disposed && other.owner === owner && other.item.id === item.id);
        if (prevIdx >= 0) {
          record.rankSeq = pool[prevIdx].rankSeq;
          pool[prevIdx].disposed = true;
          pool[prevIdx] = record;
        } else {
          const limit = waitingLimitProblem(waiting, caps, name, owner);
          if (limit) {
            safeWarn({ code: "waiting-limit", slot: name, owner, id: item.id, message: limit });
            throw new SlotError("too-many", limit);
          }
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
