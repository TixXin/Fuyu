import { readMigrationState } from "./builtin-migration-files.mjs";
import { isVerifiedOfficialOption } from "./official-option.mjs";

const ALL = "*";
const heldByDir = new Map();
const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

export function targetTrust(targetId, entry) {
  if (!isObject(entry)) {
    return { trusted: false, reason: `${targetId} has no plugins.yml entry, so it is not a verified market install; reinstall it from the market` };
  }
  const option = {
    id: targetId,
    source: entry.source ?? undefined,
    official: entry.official === true,
    verified: entry.verified === true,
    unreviewed: entry.unreviewed === true,
    trusted: entry.trusted === true,
  };
  if (isVerifiedOfficialOption(option)) return { trusted: true, reason: null };
  return { trusted: false, reason: `${targetId} is not a verified official @fuyu/ package (source ${entry.source ?? "unknown"})` };
}

export function holdBuiltins(dir, oldIds, reason) {
  if (typeof dir !== "string" || !dir) return;
  const held = heldByDir.get(dir) ?? new Map();
  for (const oldId of oldIds ?? [ALL]) held.set(oldId, reason);
  heldByDir.set(dir, held);
}

export function releaseBuiltins(dir, oldIds = null) {
  const held = heldByDir.get(dir);
  if (!held) return;
  for (const oldId of oldIds ?? [...held.keys()]) held.delete(oldId);
  if (held.size === 0) heldByDir.delete(dir);
}

export function heldReason(dir, oldId) {
  const held = heldByDir.get(dir);
  return held?.get(oldId) ?? held?.get(ALL) ?? null;
}

export function targetOwns(dir, spec, rec, entry) {
  if (rec?.activeOwner !== spec.target || heldReason(dir, spec.oldId)) return false;
  if (targetTrust(spec.target, entry).trusted) return true;
  return rec.phase === "stage3-uninstalled" && !isObject(entry);
}

export function filterPlanWithSpecs({ entries, builtins, dir, specList }) {
  const list = Array.isArray(entries) ? entries : [];
  if (specList.length === 0) return { entries, builtins, suppressedBuiltinIds: new Set(), held: [] };
  const state = dir ? readMigrationState(dir) : { entries: {} };
  const presentBuiltinIds = new Set((Array.isArray(builtins) ? builtins : []).map((b) => b.id));
  const suppressBuiltins = new Set();
  const suppressTargets = new Map();
  for (const spec of specList) {
    const targetEntry = list.find((entry) => entry?.id === spec.target) ?? null;
    if (targetOwns(dir, spec, state.entries[spec.oldId], targetEntry)) {
      suppressBuiltins.add(spec.oldId);
    } else if (presentBuiltinIds.has(spec.oldId)) {
      suppressTargets.set(spec.target, `the built-in ${spec.oldId} still owns this feature (migration stage ${spec.stage}); ${spec.target} runs only after a verified market install takes over`);
    }
  }
  const held = [];
  const nextEntries = list.filter((entry) => {
    const id = entry?.id;
    if (typeof id !== "string") return true;
    if (suppressTargets.has(id)) {
      held.push({ id, source: entry.source ?? null, reason: suppressTargets.get(id) });
      return false;
    }
    return !(suppressBuiltins.has(id) && entry.source === undefined && entry.name === undefined);
  });
  return { entries: nextEntries, builtins: builtins.filter((b) => !suppressBuiltins.has(b.id)), suppressedBuiltinIds: suppressBuiltins, held };
}
