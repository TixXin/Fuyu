import { revocationOf, satisfies, selectVersions } from "../../../../../../packages/plugin-market/src/index.mjs";
import { pinMismatch } from "./marketSourcePins.mjs";
import { isObject, marketError } from "./marketStore.mjs";

export function normalizeDependencyMap(raw) {
  if (!isObject(raw)) return {};
  const result = {};
  for (const [key, value] of Object.entries(raw)) {
    if (typeof key === "string" && key.trim() && typeof value === "string" && value.trim()) {
      result[key.trim()] = value.trim();
    }
  }
  return result;
}

export function missingRequiredPlugins(requires, installedById) {
  const deps = normalizeDependencyMap(requires);
  return Object.entries(deps)
    .filter(([depName, range]) => {
      const inst = installedById.get(depName);
      return !(inst && satisfies(inst.version, range));
    })
    .map(([depName]) => depName);
}

export function selectCompatibleDependency(plugin, range, { appVersion, platform, now, revocations }) {
  const matching = (plugin?.versions ?? []).filter((item) => satisfies(item.version, range));
  if (matching.length === 0) return null;
  const selected = selectVersions({ ...plugin, versions: matching }, { fuyuVersion: appVersion, platform, now, revocations });
  return selected.install?.entry ?? selected.manual?.entry ?? null;
}

export function planRequiredDependencies({ doc, rootName, rootEntry, installedById, appVersion, platform, now, revocations, strict = false, pins = {} }) {
  const visited = new Set([rootName]);
  const plan = [];
  const visit = (parentName, entry) => {
    const reqs = isObject(entry?.manifest?.requires) ? entry.manifest.requires : null;
    if (!reqs) return;
    for (const [depName, range] of Object.entries(reqs)) {
      if (typeof range !== "string" || !range || visited.has(depName)) continue;
      const inst = installedById.get(depName);
      if (inst && satisfies(inst.version, range) && revocationOf(revocations, depName, inst.version)?.level !== "disable") continue;
      visited.add(depName);
      const depPlugin = doc?.plugins?.find((item) => item.name === depName) ?? null;
      const depEntry = depPlugin ? selectCompatibleDependency(depPlugin, range, { appVersion, platform, now, revocations }) : null;
      if (depPlugin && inst && pinMismatch(inst, depPlugin, pins)) {
        if (strict) throw marketError("source-conflict", `Plugin ${parentName} requires ${depName}, which is installed from another source`, { plugin: parentName, dependency: depName });
        plan.push({ name: depName, plugin: null, entry: null });
        continue;
      }
      if (!depPlugin || !depEntry) {
        if (strict) {
          throw marketError("missing-dependency", `Plugin ${parentName} requires ${depName}@${range}, which is unavailable`, {
            plugin: parentName,
            dependency: depName,
            range,
          });
        }
        plan.push({ name: depName, plugin: null, entry: null });
        continue;
      }
      visit(depName, depEntry);
      plan.push({ name: depName, plugin: depPlugin, entry: depEntry });
    }
  };
  visit(rootName, rootEntry);
  return plan;
}

export function planOfflinePackageBatch(items, installedById = new Map()) {
  const byIdIndices = new Map();
  const blockedIds = new Set();
  const validById = new Map();

  for (const item of items) {
    if (!item?.ok || typeof item.id !== "string" || !item.id) continue;
    const indices = byIdIndices.get(item.id) ?? [];
    indices.push(item.index);
    byIdIndices.set(item.id, indices);
    if (item.signature?.blocked || item.revocation?.level === "disable") {
      blockedIds.add(item.id);
      continue;
    }
    if (!validById.has(item.id)) validById.set(item.id, item);
  }

  const duplicates = [];
  for (const [id, indices] of byIdIndices.entries()) {
    if (indices.length > 1) duplicates.push({ id, indices });
  }

  const missingDependencies = [];
  const missingByPlugin = new Map();
  const batchDepsByPlugin = new Map();

  for (const [id, item] of validById.entries()) {
    const reqs = normalizeDependencyMap(item.requires);
    const missing = [];
    const fromBatch = [];
    for (const [depName, range] of Object.entries(reqs)) {
      const installed = installedById.get(depName);
      if (installed && satisfies(installed.version, range)) continue;
      const batchMatch = validById.get(depName);
      if (batchMatch && satisfies(batchMatch.version, range)) {
        fromBatch.push(depName);
        continue;
      }
      let reason = "missing";
      let foundVersion = null;
      if (blockedIds.has(depName)) {
        reason = "blocked-in-batch";
      } else if (batchMatch) {
        reason = "version-mismatch";
        foundVersion = batchMatch.version;
      } else if (installed) {
        reason = "version-mismatch";
        foundVersion = installed.version;
      }
      const entry = { plugin: id, dependency: depName, range, reason, foundVersion };
      missing.push({ name: depName, range, reason, foundVersion });
      missingDependencies.push(entry);
    }
    missingByPlugin.set(id, missing);
    batchDepsByPlugin.set(id, fromBatch);
  }

  const inDegree = new Map();
  const dependents = new Map();
  for (const id of validById.keys()) {
    inDegree.set(id, 0);
    dependents.set(id, []);
  }
  for (const [id, deps] of batchDepsByPlugin.entries()) {
    for (const dep of deps) {
      if (!validById.has(dep) || dep === id) continue;
      inDegree.set(id, (inDegree.get(id) ?? 0) + 1);
      dependents.get(dep).push(id);
    }
  }

  const queue = [];
  for (const [id, deg] of inDegree.entries()) {
    if (deg === 0) queue.push(id);
  }
  const order = [];
  while (queue.length > 0) {
    const current = queue.shift();
    order.push(current);
    for (const next of dependents.get(current) ?? []) {
      const deg = (inDegree.get(next) ?? 0) - 1;
      inDegree.set(next, deg);
      if (deg === 0) queue.push(next);
    }
  }

  const remaining = [...validById.keys()].filter((id) => !order.includes(id));
  const cycles = remaining.length > 0 ? [remaining] : [];

  return {
    order,
    duplicates,
    cycles,
    missingDependencies,
    missingByPlugin,
    batchDepsByPlugin,
    dependents,
  };
}

export function excludeBrokenBatchEntries(order, missingByPlugin, batchDepsByPlugin) {
  const excluded = new Map();
  const keptIds = [];
  for (const id of order) {
    const directMissing = missingByPlugin.get(id) ?? [];
    if (directMissing.length > 0) {
      const detail = directMissing.map((dep) => `${dep.name}@${dep.range} (${dep.reason})`).join(", ");
      excluded.set(id, {
        code: "missing-dependency",
        dependencies: directMissing.map((dep) => dep.name),
        message: `Missing required dependencies for ${id}: ${detail}`,
      });
      continue;
    }
    const droppedDeps = (batchDepsByPlugin.get(id) ?? []).filter((dep) => excluded.has(dep));
    if (droppedDeps.length > 0) {
      excluded.set(id, {
        code: "missing-dependency",
        reason: "dependency-excluded",
        dependencies: droppedDeps,
        message: `Required dependency excluded from batch for ${id}: ${droppedDeps.join(", ")}`,
      });
      continue;
    }
    keptIds.push(id);
  }
  return { keptIds, excluded };
}
