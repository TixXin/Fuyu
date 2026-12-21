import { join } from "node:path";
import { APP_RENAMED, APP_RENAMED_SPECS, STAGE_ENV_VAR } from "../app/renamedBuiltins.mjs";
import {
  MIGRATION_STATE_FILE,
  copyAndVerifyDataTree,
  dataFingerprint,
  inspectTargetPackage,
  migrateKeybindings,
  readMigrationState,
  resolveDataRoot,
  verifyDataTree,
  writeMigrationState,
} from "./builtin-migration-files.mjs";
import { filterPlanWithSpecs, heldReason, holdBuiltins, releaseBuiltins, targetTrust } from "./builtin-migration-owner.mjs";
import {
  BuiltinMigrationWatchdog as WatchdogImpl,
  MIGRATION_WATCHDOG_MS,
} from "./builtin-migration-watchdog.mjs";
import { readYamlMigrationInfo, writeEntryDisabled } from "./builtin-migration-yml.mjs";
import { dataDirOf } from "./data.mjs";
import { loadSwitches } from "./switch-recovery.mjs";

export { MIGRATION_STATE_FILE, MIGRATION_WATCHDOG_MS, heldReason, holdBuiltins, inspectTargetPackage, readMigrationState, releaseBuiltins, writeMigrationState };
export const RENAMED = APP_RENAMED;
export const RENAMED_SPECS = APP_RENAMED_SPECS;

const activeSpecsByDir = new Map();

export function setActiveMigrationSpecs(dir, specs) {
  if (typeof dir !== "string" || !dir) return () => {};
  if (specs === undefined) {
    activeSpecsByDir.delete(dir);
    return () => {};
  }
  activeSpecsByDir.set(dir, specs);
  return () => {
    if (activeSpecsByDir.get(dir) === specs) activeSpecsByDir.delete(dir);
  };
}

export function getActiveMigrationSpecs(dir) {
  if (typeof dir === "string" && activeSpecsByDir.has(dir)) {
    return activeSpecsByDir.get(dir);
  }
  return RENAMED_SPECS;
}

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const errorText = (error) => String(error?.message ?? error);

function parseStageOverrideMap(envValue) {
  const out = {};
  if (typeof envValue !== "string" || !envValue.trim()) return out;
  for (const token of envValue.split(",")) {
    const trimmed = token.trim();
    if (!trimmed) continue;
    if (/^[123]$/.test(trimmed)) {
      out["*"] = Number(trimmed);
      continue;
    }
    const eq = trimmed.indexOf("=");
    if (eq > 0) {
      const id = trimmed.slice(0, eq).trim();
      const val = trimmed.slice(eq + 1).trim();
      if (id && /^[123]$/.test(val)) out[id] = Number(val);
    }
  }
  return out;
}

export function normalizeMigrationSpecs(specs = RENAMED_SPECS, envValue = process.env[STAGE_ENV_VAR]) {
  const raw = isObject(specs) ? specs : {};
  const overrides = specs === RENAMED_SPECS ? parseStageOverrideMap(envValue) : {};
  const normalized = {};
  for (const [oldId, item] of Object.entries(raw)) {
    if (!oldId || !isObject(item) || typeof item.target !== "string" || !item.target.trim()) continue;
    const baseStage = item.stage === 2 ? 2 : item.stage === 3 ? 3 : 1;
    const stage = overrides[oldId] ?? overrides["*"] ?? baseStage;
    normalized[oldId] = {
      oldId,
      target: item.target.trim(),
      stage,
      requiredServices: Array.isArray(item.requiredServices)
        ? item.requiredServices.filter((svc) => typeof svc === "string" && svc.trim() !== "")
        : [],
      shortcutSettings: isObject(item.shortcutSettings) ? { ...item.shortcutSettings } : null,
    };
  }
  return normalized;
}

function validateLayoutPayload(layoutRaw) {
  if (layoutRaw === undefined || layoutRaw === null || layoutRaw === "") return { ok: true };
  if (typeof layoutRaw !== "string") return { ok: false, reason: "layout payload is not a string" };
  try {
    const parsed = JSON.parse(layoutRaw);
    if (!isObject(parsed)) return { ok: false, reason: "layout payload is not a JSON object" };
    if (parsed.widgets !== undefined && !Array.isArray(parsed.widgets)) {
      return { ok: false, reason: "layout widgets field is not an array" };
    }
    return { ok: true };
  } catch (error) {
    return { ok: false, reason: `invalid layout JSON: ${error?.message ?? error}` };
  }
}

function builtinSwitchOf(ymlInfo, prev, knownSwitches, oldId) {
  return {
    wasEnabled: ymlInfo.old ? !ymlInfo.old.disabled : (prev?.builtinWasEnabled ?? knownSwitches[oldId]?.enabled ?? true),
    oldConfig: ymlInfo.old?.config ?? prev?.builtinConfig ?? knownSwitches[oldId]?.config ?? {},
  };
}

function builtinOwned(prev, spec, phase, extra = {}) {
  return { ...prev, target: spec.target, stage: spec.stage, phase, activeOwner: spec.oldId, builtinRetired: false, dataAuthority: spec.oldId, validationError: null, ...extra };
}

function stage1Entry({ prev, spec, dataRoot, ymlIntact, pkg, wasEnabled, oldConfig, layoutCheck = { ok: true } }) {
  const dataDir = dataDirOf(dataRoot, spec.oldId);
  const print = dataFingerprint(dataDir);
  const unchanged = print.ok && prev?.dataVerified === true && prev?.dataFingerprint === print.fingerprint;
  const dataCheck = !print.ok ? { ok: false, reason: print.reason } : unchanged ? { ok: true } : verifyDataTree(dataDir);
  const ok = ymlIntact && dataCheck.ok && layoutCheck.ok;
  return builtinOwned(prev, { ...spec, stage: 1 }, ok ? (pkg.installed && pkg.valid ? "stage1-verified" : "stage1-pending") : "stage1-invalid", {
    builtinWasEnabled: wasEnabled,
    builtinConfig: oldConfig,
    dataVerified: dataCheck.ok,
    dataFingerprint: dataCheck.ok ? print.fingerprint : null,
    installedVersion: pkg.version,
    validationError: ok ? null : (dataCheck.reason ?? layoutCheck.reason ?? "plugins.yml is not readable"),
    rollback: null,
  });
}

function settle(state, oldId, next, now) {
  const prev = state.entries[oldId];
  const { updatedAt: _before, ...was } = prev ?? {};
  const { updatedAt: _after, ...is } = next;
  if (prev && JSON.stringify(was) === JSON.stringify(is)) return false;
  state.entries[oldId] = { ...next, updatedAt: now() };
  return true;
}

export function runStage1Validation({
  dir,
  config = "plugins.yml",
  dataDir = null,
  specs = RENAMED_SPECS,
  layoutRaw = null,
  now = Date.now,
} = {}) {
  const resolvedSpecs = normalizeMigrationSpecs(specs);
  const dataRoot = resolveDataRoot(dir, dataDir);
  const ymlFile = join(dir, config);
  const knownSwitches = loadSwitches(dir);
  const state = readMigrationState(dir);
  const layoutCheck = validateLayoutPayload(layoutRaw);
  const results = {};
  let dirty = Boolean(state.corrupt);
  for (const [oldId, spec] of Object.entries(resolvedSpecs)) {
    const prev = state.entries[oldId] ?? null;
    const ymlInfo = readYamlMigrationInfo(ymlFile, oldId, spec.target);
    const { wasEnabled, oldConfig } = builtinSwitchOf(ymlInfo, prev, knownSwitches, oldId);
    const pkg = inspectTargetPackage(dir, spec.target);
    const next = stage1Entry({ prev, spec, dataRoot, ymlIntact: ymlInfo.intact, pkg, wasEnabled, oldConfig, layoutCheck });
    dirty = settle(state, oldId, next, now) || dirty;
    results[oldId] = state.entries[oldId];
  }
  if (dirty) writeMigrationState(dir, state);
  return results;
}

function prepareOne({ dir, ymlFile, dataRoot, knownSwitches, legacyShortcuts, now }, spec, prev) {
  const { oldId, target } = spec;
  const ymlInfo = readYamlMigrationInfo(ymlFile, oldId, target);
  const { wasEnabled, oldConfig } = builtinSwitchOf(ymlInfo, prev, knownSwitches, oldId);
  const pkg = inspectTargetPackage(dir, target);
  const base = { builtinWasEnabled: wasEnabled, builtinConfig: oldConfig, installedVersion: pkg.version };
  const leave = (entry) => {
    if (prev?.activeOwner !== target || !ymlInfo.intact || !ymlInfo.target) return entry;
    try {
      writeEntryDisabled(ymlFile, oldId, ymlInfo.target.disabled === true);
      return { ...entry, switchMoveError: null };
    } catch (error) {
      return { ...entry, switchMoveError: errorText(error) };
    }
  };
  const rolledBack = (reason) => leave(builtinOwned(prev, spec, "rolled-back", { ...base, rollback: { reason, packageVersion: pkg.version ?? "unknown", at: now() } }));

  if (spec.stage === 1) return leave(stage1Entry({ prev, spec, dataRoot, ymlIntact: ymlInfo.intact, pkg, wasEnabled, oldConfig }));
  if (!ymlInfo.intact) return builtinOwned(prev, spec, "config-corrupt", base);
  if (!pkg.installed && spec.stage === 3) {
    return { ...prev, target, stage: 3, phase: "stage3-uninstalled", activeOwner: target, builtinRetired: true, ...base, installedVersion: null };
  }
  if (!pkg.installed) return leave(builtinOwned(prev, spec, "waiting-package", { ...base, installedVersion: null }));
  if (!pkg.valid) return rolledBack(pkg.reason ?? `invalid package ${target}`);
  const trust = targetTrust(target, ymlInfo.target);
  if (!trust.trusted) return leave(builtinOwned(prev, spec, "untrusted-target", { ...base, validationError: trust.reason }));
  if (spec.stage === 2 && prev?.phase === "rolled-back" && prev?.rollback?.packageVersion && prev.rollback.packageVersion === pkg.version) {
    return leave({ ...prev, stage: 2, activeOwner: oldId, builtinRetired: false, dataAuthority: oldId });
  }
  const copied = copyAndVerifyDataTree(dataRoot, oldId, target, { seedConfig: oldConfig });
  if (!copied.ok) return rolledBack(copied.reason ?? "data migration verification failed");
  if (prev?.activeOwner !== target) writeEntryDisabled(ymlFile, target, !wasEnabled);
  const shortcutsForOld = isObject(legacyShortcuts?.[oldId]) ? legacyShortcuts[oldId] : null;
  const shortcutsMigrated = migrateKeybindings(dir, oldId, target, shortcutsForOld) || Boolean(prev?.shortcutsMigrated);
  const alreadyHealthy = (prev?.phase === "stage2-active" || prev?.phase === "stage3-retired") && prev?.installedVersion === pkg.version;
  return {
    ...prev,
    target,
    stage: spec.stage,
    phase: spec.stage === 3 ? "stage3-retired" : (alreadyHealthy ? "stage2-active" : "stage2-starting"),
    activeOwner: target,
    builtinRetired: spec.stage === 3,
    ...base,
    dataCopied: true,
    dataVerified: true,
    dataAuthority: target,
    validationError: null,
    shortcutsMigrated,
    rollback: null,
  };
}

export function prepareBuiltinMigration({
  dir,
  config = "plugins.yml",
  dataDir = null,
  specs = RENAMED_SPECS,
  legacyShortcuts = null,
  now = Date.now,
} = {}) {
  const resolvedSpecs = normalizeMigrationSpecs(specs);
  if (Object.keys(resolvedSpecs).length === 0) return readMigrationState(dir);
  const context = { dir, ymlFile: join(dir, config), dataRoot: resolveDataRoot(dir, dataDir), knownSwitches: loadSwitches(dir), legacyShortcuts, now };
  const state = readMigrationState(dir);
  const corrupt = state.corrupt ?? null;
  let dirty = Boolean(corrupt);
  for (const [oldId, spec] of Object.entries(resolvedSpecs)) {
    const prev = state.entries[oldId] ?? null;
    let next;
    try {
      next = corrupt
        ? builtinOwned(prev, spec, "state-corrupt", { validationError: `builtin-migration.json could not be read (${corrupt}); the built-in stays in charge for this start` })
        : prepareOne(context, spec, prev);
    } catch (error) {
      next = builtinOwned(prev, spec, "prepare-failed", { validationError: errorText(error) });
    }
    dirty = settle(state, oldId, next, now) || dirty;
  }
  if (dirty) {
    try {
      writeMigrationState(dir, state);
      releaseBuiltins(dir);
    } catch (error) {
      holdBuiltins(dir, null, `could not save builtin-migration.json: ${errorText(error)}`);
    }
  }
  return state;
}

export function filterMigrationPlan({ entries, builtins, dir, specs = RENAMED_SPECS } = {}) {
  return filterPlanWithSpecs({ entries, builtins, dir, specList: Object.values(normalizeMigrationSpecs(specs)) });
}

export class BuiltinMigrationWatchdog extends WatchdogImpl {
  constructor(options = {}) {
    super({ specs: RENAMED_SPECS, ...options, normalizeSpecs: normalizeMigrationSpecs });
  }
}
