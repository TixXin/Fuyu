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
