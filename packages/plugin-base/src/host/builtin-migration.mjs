import { join } from "node:path";
import { APP_RENAMED, APP_RENAMED_SPECS, STAGE_ENV_VAR } from "../app/renamedBuiltins.mjs";
import {
  MIGRATION_STATE_FILE,
  copyAndVerifyDataTree,
  inspectTargetPackage,
  migrateKeybindings,
  readMigrationState,
  resolveDataRoot,
  verifyDataTree,
  writeMigrationState,
} from "./builtin-migration-files.mjs";
import { ensureTargetInPluginsYml, readYamlMigrationInfo } from "./builtin-migration-yml.mjs";
import {
  BuiltinMigrationWatchdog as WatchdogImpl,
  MIGRATION_WATCHDOG_MS,
} from "./builtin-migration-watchdog.mjs";
import { dataDirOf } from "./data.mjs";
import { loadSwitches } from "./switch-recovery.mjs";

export { MIGRATION_STATE_FILE, MIGRATION_WATCHDOG_MS, inspectTargetPackage, readMigrationState, writeMigrationState };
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

function isTargetTrustedInYml(targetEntry) {
  if (!targetEntry) return true;
  if (targetEntry.unreviewed === true) return false;
  if (targetEntry.source === "manual") return targetEntry.verified === true && targetEntry.official === true;
  if (targetEntry.source === "market") return targetEntry.official === true;
  return false;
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
  const results = {};

  for (const [oldId, spec] of Object.entries(resolvedSpecs)) {
    const ymlInfo = readYamlMigrationInfo(ymlFile, oldId, spec.target);
    const dataCheck = verifyDataTree(dataDirOf(dataRoot, oldId));
    const layoutCheck = validateLayoutPayload(layoutRaw);
    const pkg = inspectTargetPackage(dir, spec.target);
    const prev = state.entries[oldId] ?? null;
    const wasEnabled = ymlInfo.old ? !ymlInfo.old.disabled : (knownSwitches[oldId]?.enabled ?? true);
    const oldConfig = ymlInfo.old?.config ?? knownSwitches[oldId]?.config ?? {};
    const ok = ymlInfo.intact && dataCheck.ok && layoutCheck.ok;
    const entry = {
      ...prev,
      target: spec.target,
      stage: 1,
      phase: ok ? (pkg.installed && pkg.valid ? "stage1-verified" : "stage1-pending") : "stage1-invalid",
      activeOwner: oldId,
      builtinWasEnabled: wasEnabled,
      builtinConfig: oldConfig,
      dataVerified: dataCheck.ok,
      installedVersion: pkg.version,
      validationError: ok ? null : (dataCheck.reason ?? layoutCheck.reason ?? "plugins.yml is not readable"),
      updatedAt: now(),
    };
    state.entries[oldId] = entry;
    results[oldId] = entry;
  }

  writeMigrationState(dir, state);
  return results;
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

  const dataRoot = resolveDataRoot(dir, dataDir);
  const ymlFile = join(dir, config);
  const knownSwitches = loadSwitches(dir);
  const state = readMigrationState(dir);
  let dirty = false;

  for (const [oldId, spec] of Object.entries(resolvedSpecs)) {
    const prev = state.entries[oldId] ?? null;
    const ymlInfo = readYamlMigrationInfo(ymlFile, oldId, spec.target);
    const wasEnabled = ymlInfo.old
      ? !ymlInfo.old.disabled
      : (prev?.builtinWasEnabled ?? knownSwitches[oldId]?.enabled ?? true);
    const oldConfig = ymlInfo.old?.config ?? prev?.builtinConfig ?? knownSwitches[oldId]?.config ?? {};
    const pkg = inspectTargetPackage(dir, spec.target);

    if (spec.stage === 1) {
      const dataCheck = verifyDataTree(dataDirOf(dataRoot, oldId));
      const nextPhase = dataCheck.ok ? (pkg.installed && pkg.valid ? "stage1-verified" : "stage1-pending") : "stage1-invalid";
      state.entries[oldId] = {
        ...prev,
        target: spec.target,
        stage: 1,
        phase: nextPhase,
        activeOwner: oldId,
        builtinRetired: false,
        builtinWasEnabled: wasEnabled,
        builtinConfig: oldConfig,
        dataVerified: dataCheck.ok,
        installedVersion: pkg.version,
        rollback: null,
        updatedAt: now(),
      };
      dirty = true;
      continue;
    }

    if (!ymlInfo.intact) {
      state.entries[oldId] = {
        ...prev,
        target: spec.target,
        stage: spec.stage,
        phase: "config-corrupt",
        activeOwner: oldId,
        builtinWasEnabled: wasEnabled,
        builtinConfig: oldConfig,
        updatedAt: now(),
      };
      dirty = true;
      continue;
    }

    if (!pkg.installed) {
      const retired = spec.stage === 3;
      state.entries[oldId] = {
        ...prev,
        target: spec.target,
        stage: spec.stage,
        phase: retired ? "stage3-uninstalled" : "waiting-package",
        activeOwner: retired ? spec.target : oldId,
        builtinRetired: retired,
        builtinWasEnabled: wasEnabled,
        builtinConfig: oldConfig,
        installedVersion: null,
        updatedAt: now(),
      };
      dirty = true;
      continue;
    }

    if (!pkg.valid) {
      state.entries[oldId] = {
        ...prev,
        target: spec.target,
        stage: spec.stage,
        phase: "rolled-back",
        activeOwner: oldId,
        builtinRetired: false,
        builtinWasEnabled: wasEnabled,
        builtinConfig: oldConfig,
        installedVersion: pkg.version,
        rollback: {
          reason: pkg.reason ?? `invalid package ${spec.target}`,
          packageVersion: pkg.version ?? "unknown",
          at: now(),
        },
        updatedAt: now(),
      };
      dirty = true;
      continue;
    }

    if (!isTargetTrustedInYml(ymlInfo.target)) {
      state.entries[oldId] = {
        ...prev,
        target: spec.target,
        stage: spec.stage,
        phase: "untrusted-target",
        activeOwner: oldId,
        builtinRetired: false,
        builtinWasEnabled: wasEnabled,
        builtinConfig: oldConfig,
        installedVersion: pkg.version,
        updatedAt: now(),
      };
      dirty = true;
      continue;
    }

    if (
      spec.stage === 2 &&
      prev?.phase === "rolled-back" &&
      prev?.rollback?.packageVersion &&
      prev.rollback.packageVersion === pkg.version
    ) {
      if (prev.activeOwner !== oldId || prev.stage !== 2) {
        state.entries[oldId] = { ...prev, stage: 2, activeOwner: oldId, builtinRetired: false, updatedAt: now() };
        dirty = true;
      }
      continue;
    }

    const copied = copyAndVerifyDataTree(dataRoot, oldId, spec.target, { seedConfig: oldConfig });
    if (!copied.ok) {
      state.entries[oldId] = {
        ...prev,
        target: spec.target,
        stage: spec.stage,
        phase: "rolled-back",
        activeOwner: oldId,
        builtinRetired: false,
        builtinWasEnabled: wasEnabled,
        builtinConfig: oldConfig,
        installedVersion: pkg.version,
        rollback: {
          reason: copied.reason ?? "data migration verification failed",
          packageVersion: pkg.version,
          at: now(),
        },
        updatedAt: now(),
      };
      dirty = true;
      continue;
    }

    const inheritDisabled = !prev?.ymlRewritten && !wasEnabled;
    ensureTargetInPluginsYml(ymlFile, ymlInfo, { targetId: spec.target, disabled: inheritDisabled });
    const shortcutsForOld = isObject(legacyShortcuts?.[oldId]) ? legacyShortcuts[oldId] : null;
    const shortcutsMigrated = migrateKeybindings(dir, oldId, spec.target, shortcutsForOld) || Boolean(prev?.shortcutsMigrated);
    const alreadyHealthy =
      (prev?.phase === "stage2-active" || prev?.phase === "stage3-retired") &&
      prev?.installedVersion === pkg.version;

    state.entries[oldId] = {
      ...prev,
      target: spec.target,
      stage: spec.stage,
      phase: spec.stage === 3 ? "stage3-retired" : (alreadyHealthy ? "stage2-active" : "stage2-starting"),
      activeOwner: spec.target,
      builtinRetired: spec.stage === 3,
      builtinWasEnabled: wasEnabled,
      builtinConfig: oldConfig,
      dataCopied: true,
      dataVerified: true,
      ymlRewritten: true,
      shortcutsMigrated,
      installedVersion: pkg.version,
      rollback: null,
      updatedAt: now(),
    };
    dirty = true;
  }

  if (dirty) writeMigrationState(dir, state);
  return state;
}

export function filterMigrationPlan({ entries, builtins, dir, specs = RENAMED_SPECS } = {}) {
  const resolvedSpecs = normalizeMigrationSpecs(specs);
  const specList = Object.values(resolvedSpecs);
  if (specList.length === 0) return { entries, builtins, suppressedBuiltinIds: new Set() };

  const state = dir ? readMigrationState(dir) : { entries: {} };
  const presentBuiltinIds = new Set((Array.isArray(builtins) ? builtins : []).map((b) => b.id));
  const suppressBuiltins = new Set();
  const suppressTargets = new Set();

  for (const spec of specList) {
    const rec = state.entries[spec.oldId];
    const activeOwner = rec?.activeOwner ?? spec.oldId;
    if (activeOwner === spec.target) {
      suppressBuiltins.add(spec.oldId);
    } else if (presentBuiltinIds.has(spec.oldId)) {
      suppressTargets.add(spec.target);
    }
  }

  const nextBuiltins = builtins.filter((b) => !suppressBuiltins.has(b.id));
  const nextEntries = (Array.isArray(entries) ? entries : []).filter((entry) => {
    const id = entry?.id;
    if (typeof id !== "string") return true;
    if (suppressTargets.has(id)) return false;
    if (suppressBuiltins.has(id) && entry.source === undefined && entry.name === undefined) return false;
    return true;
  });

  return { entries: nextEntries, builtins: nextBuiltins, suppressedBuiltinIds: suppressBuiltins };
}

export class BuiltinMigrationWatchdog extends WatchdogImpl {
  constructor(options = {}) {
    super({ specs: RENAMED_SPECS, ...options, normalizeSpecs: normalizeMigrationSpecs });
  }
}
