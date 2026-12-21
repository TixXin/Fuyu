import {
  getActiveMigrationSpecs,
  heldReason,
  inspectTargetPackage,
  normalizeMigrationSpecs,
  prepareBuiltinMigration,
  readMigrationState,
  runStage1Validation,
  writeMigrationState,
} from "../../../../../../packages/plugin-base/src/host/builtin-migration.mjs";

export function markMigrationTargetUninstalled(pluginsDir, uninstalledId, specs = undefined, now = Date.now) {
  if (typeof pluginsDir !== "string" || !pluginsDir || typeof uninstalledId !== "string" || !uninstalledId) return false;
  const resolvedSpecs = normalizeMigrationSpecs(specs ?? getActiveMigrationSpecs(pluginsDir));
  const matched = Object.values(resolvedSpecs).find((item) => item.target === uninstalledId);
  if (!matched) return false;
  const state = readMigrationState(pluginsDir);
  const prev = state.entries[matched.oldId] ?? { target: matched.target, stage: matched.stage };
  state.entries[matched.oldId] = {
    ...prev,
    userUninstalled: true,
    activeOwner: matched.stage >= 3 ? matched.target : matched.oldId,
    updatedAt: now(),
  };
  writeMigrationState(pluginsDir, state);
  return true;
}

export function clearMigrationTargetUninstalled(pluginsDir, installedId, specs = undefined, now = Date.now) {
  if (typeof pluginsDir !== "string" || !pluginsDir || typeof installedId !== "string" || !installedId) return false;
  const resolvedSpecs = normalizeMigrationSpecs(specs ?? getActiveMigrationSpecs(pluginsDir));
  const matched = Object.values(resolvedSpecs).find((item) => item.target === installedId);
  if (!matched) return false;
  const state = readMigrationState(pluginsDir);
  const prev = state.entries[matched.oldId];
  let changed = false;
  if (prev?.userUninstalled) {
    state.entries[matched.oldId] = {
      ...prev,
      userUninstalled: false,
      updatedAt: now(),
    };
    writeMigrationState(pluginsDir, state);
    changed = true;
  }
  const singleSpec = { [matched.oldId]: matched };
  if (matched.stage === 1) {
    runStage1Validation({ dir: pluginsDir, specs: singleSpec, now });
  } else {
    prepareBuiltinMigration({ dir: pluginsDir, specs: singleSpec, now });
  }
  return changed;
}

export async function reconcileBuiltinMigrationsFromMarket({
  pluginsDir,
  specs = undefined,
  doc = null,
  installOne = null,
  onConfigChanged = null,
  readLayoutRaw = null,
  nowFn = Date.now,
} = {}) {
  const resolvedSpecs = normalizeMigrationSpecs(specs ?? getActiveMigrationSpecs(pluginsDir));
  const specList = Object.values(resolvedSpecs);
  if (specList.length === 0) return { installed: [], tookOver: [] };

  const byName = doc && Array.isArray(doc.plugins) ? new Map(doc.plugins.map((p) => [p.name, p])) : new Map();
  const state = readMigrationState(pluginsDir);
  const installed = [];
  const tookOver = [];
  const layoutRaw = typeof readLayoutRaw === "function" ? await Promise.resolve(readLayoutRaw()).catch(() => null) : null;

  for (const spec of specList) {
    const prev = state.entries[spec.oldId] ?? null;
    if (prev?.userUninstalled === true) continue;

    let pkg = inspectTargetPackage(pluginsDir, spec.target);
    const wasInstalled = pkg.installed && pkg.valid;

    if (!wasInstalled && typeof installOne === "function") {
      const marketEntry = byName.get(spec.target);
      if (marketEntry?.publisher?.official === true && Array.isArray(marketEntry.versions) && marketEntry.versions.length > 0) {
        try {
          await installOne({ name: spec.target }, { announce: false });
          installed.push(spec.target);
          pkg = inspectTargetPackage(pluginsDir, spec.target);
        } catch {
          pkg = inspectTargetPackage(pluginsDir, spec.target);
        }
      }
    }

    if (spec.stage === 1) {
      runStage1Validation({
        dir: pluginsDir,
        specs: { [spec.oldId]: spec },
        layoutRaw,
        now: nowFn,
      });
      continue;
    }

    const freshState = readMigrationState(pluginsDir);
    const current = freshState.entries[spec.oldId] ?? null;
    if (
      wasInstalled &&
      pkg.installed &&
      pkg.valid &&
      current?.stage === spec.stage &&
      current?.installedVersion === pkg.version &&
      (current.phase === "stage2-starting" ||
        current.phase === "stage2-active" ||
        current.phase === "rolled-back" ||
        current.phase === "stage3-retired")
    ) {
      continue;
    }

    const updated = prepareBuiltinMigration({
      dir: pluginsDir,
      specs: { [spec.oldId]: spec },
      now: nowFn,
    });
    const nextRec = updated.entries[spec.oldId];
    if (nextRec?.activeOwner === spec.target && current?.activeOwner !== spec.target) {
      tookOver.push(spec.target);
    }
  }

  if (tookOver.length > 0 && typeof onConfigChanged === "function") {
    await onConfigChanged();
  }

  return { installed, tookOver };
}

const ACTIVE_TARGET_PHASES = new Set(["stage2-starting", "stage2-active", "stage3-retired"]);

export function readStage1MigrationTargets(pluginsDir, specs = undefined) {
  const out = new Map();
  if (typeof pluginsDir !== "string" || !pluginsDir) return out;
  const state = readMigrationState(pluginsDir);
  const resolvedSpecs = normalizeMigrationSpecs(specs ?? getActiveMigrationSpecs(pluginsDir));
  for (const [oldId, spec] of Object.entries(resolvedSpecs)) {
    const target = spec.target;
    if (!target) continue;
    const entry = state.entries && typeof state.entries[oldId] === "object" ? state.entries[oldId] : null;
    if (entry?.userUninstalled === true) continue;
    const isHeld = Boolean(heldReason(pluginsDir, oldId));
    if (entry?.activeOwner === target && !isHeld) continue;
    const rawPhase = typeof entry?.phase === "string" && entry.phase.trim() ? entry.phase.trim() : "";
    const phase = isHeld && ACTIVE_TARGET_PHASES.has(rawPhase)
      ? "held"
      : rawPhase || (spec.stage === 1 ? "stage1-pending" : "waiting-package");
    out.set(target, { builtinId: oldId, phase });
  }
  return out;
}

export function attachStage1MigrationSnapshot(snapshot, pluginsDir, specs = undefined) {
  if (!snapshot || typeof snapshot !== "object") return snapshot;
  const targets = readStage1MigrationTargets(pluginsDir, specs);
  if (targets.size === 0) return snapshot;
  const plugins = Array.isArray(snapshot.plugins)
    ? snapshot.plugins.map((plugin) => {
        const pending = plugin?.installedVersion ? targets.get(plugin.name) : undefined;
        return pending ? { ...plugin, pendingBuiltinMigration: pending } : plugin;
      })
    : snapshot.plugins;
  const installed = Array.isArray(snapshot.installed)
    ? snapshot.installed.map((item) => {
        const pending = item?.id ? targets.get(item.id) : undefined;
        return pending ? { ...item, pendingBuiltinMigration: pending } : item;
      })
    : snapshot.installed;
  return { ...snapshot, plugins, installed };
}
