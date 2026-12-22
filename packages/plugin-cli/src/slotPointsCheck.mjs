import { existsSync, readdirSync, readFileSync, realpathSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { canDeclareSlotPoint, HOST_SLOTS, SERVICE_NAME, SLOTS } from "@fuyu/plugin-base/protocol";
import { parseManifestText } from "./manifest-text.mjs";

const KNOWN_SLOTS = Object.freeze([...Object.keys(SLOTS), ...HOST_SLOTS]);
const MAX_SIBLING_SCAN = 256;

function safeRealpath(target) {
  try {
    return realpathSync(target);
  } catch {
    return resolve(target);
  }
}

function isTempRoot(dir) {
  return safeRealpath(dir) === safeRealpath(tmpdir());
}

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function readPkgJson(file) {
  if (!existsSync(file)) return null;
  try {
    const parsed = parseManifestText(readFileSync(file, "utf8"));
    return isObject(parsed) && typeof parsed.name === "string" ? parsed : null;
  } catch {
    return null;
  }
}

function dependencyNamesOf(pkg, appKey) {
  const app = pkg?.[appKey];
  if (!isObject(app)) return [];
  const names = new Set();
  for (const field of ["requires", "enhances"]) {
    if (!isObject(app[field])) continue;
    for (const name of Object.keys(app[field])) {
      if (typeof name === "string" && name.trim() !== "") names.add(name);
    }
  }
  return [...names];
}

function readDirectCandidate(resolvedRoot, parentDir, dep) {
  const parts = dep.split("/");
  const candidates = [
    join(resolvedRoot, "node_modules", ...parts, "package.json"),
    join(parentDir, ...parts, "package.json"),
  ];
  if (parts.length === 2 && parts[0].startsWith("@")) {
    candidates.push(join(parentDir, parts[1], "package.json"));
  }
  for (const file of candidates) {
    const found = readPkgJson(file);
    if (found && found.name === dep) return found;
  }
  return null;
}

function scanSiblingWorkspace(parentDir) {
  const found = new Map();
  if (isTempRoot(parentDir)) return found;
  let entries;
  try {
    entries = readdirSync(parentDir, { withFileTypes: true });
  } catch {
    return found;
  }
  if (entries.length > MAX_SIBLING_SCAN) return found;
  for (const entry of entries) {
    if (!entry.isDirectory() || entry.name === "node_modules" || entry.name.startsWith(".")) continue;
    const directPkg = readPkgJson(join(parentDir, entry.name, "package.json"));
    if (directPkg) {
      found.set(directPkg.name, { pkg: directPkg, dir: join(parentDir, entry.name) });
      continue;
    }
    if (entry.name.startsWith("@")) {
      let scopedEntries = [];
      try {
        scopedEntries = readdirSync(join(parentDir, entry.name), { withFileTypes: true });
      } catch {}
      for (const sub of scopedEntries.slice(0, MAX_SIBLING_SCAN)) {
        if (!sub.isDirectory()) continue;
        const subPkg = readPkgJson(join(parentDir, entry.name, sub.name, "package.json"));
        if (subPkg) found.set(subPkg.name, { pkg: subPkg, dir: join(parentDir, entry.name, sub.name) });
      }
    }
  }
  return found;
}

export function discoverDependencyManifests(root, pkg, appKey = "fuyu", provided = null) {
  const catalog = new Map();
  if (provided instanceof Map) {
    for (const [name, item] of provided.entries()) {
      if (isObject(item)) catalog.set(name, item);
    }
  } else if (isObject(provided)) {
    for (const [name, item] of Object.entries(provided)) {
      if (isObject(item)) catalog.set(name, item);
    }
  }
  if (isObject(pkg) && typeof pkg.name === "string") catalog.set(pkg.name, pkg);
  const initialDeps = dependencyNamesOf(pkg, appKey);
  if (initialDeps.length === 0) return catalog;
  const resolvedRoot = resolve(root);
  const parentDir = dirname(resolvedRoot);
  let scannedSiblings = false;
  const queue = [...initialDeps];
  const visited = new Set(isObject(pkg) && typeof pkg.name === "string" ? [pkg.name] : []);
  while (queue.length > 0) {
    const dep = queue.shift();
    if (!dep || visited.has(dep)) continue;
    visited.add(dep);
    let depPkg = catalog.get(dep) ?? null;
    if (!depPkg) {
      depPkg = readDirectCandidate(resolvedRoot, parentDir, dep);
      if (depPkg) catalog.set(dep, depPkg);
    }
    if (!depPkg && !scannedSiblings) {
      scannedSiblings = true;
      for (const [name, record] of scanSiblingWorkspace(parentDir).entries()) {
        if (!catalog.has(name)) catalog.set(name, record.pkg);
      }
      depPkg = catalog.get(dep) ?? null;
    }
    if (depPkg) {
      for (const nested of dependencyNamesOf(depPkg, appKey)) {
        if (!visited.has(nested)) queue.push(nested);
      }
    }
  }
  return catalog;
}

function findTargetSlotPoint(slotName, pkg, appKey, targetManifests) {
  const app = pkg?.[appKey];
  if (
    isObject(app?.slotPoints) &&
    isObject(app.slotPoints[slotName]) &&
    canDeclareSlotPoint(pkg.name, slotName, { official: String(pkg?.name ?? "").startsWith("@fuyu/") })
  ) {
    return { owner: pkg.name, spec: app.slotPoints[slotName] };
  }
  for (const dep of dependencyNamesOf(pkg, appKey)) {
    const depPkg = targetManifests.get(dep);
    const depApp = depPkg?.[appKey];
    if (
      isObject(depApp?.slotPoints) &&
      isObject(depApp.slotPoints[slotName]) &&
      canDeclareSlotPoint(dep, slotName, { official: String(dep).startsWith("@fuyu/") })
    ) {
      return { owner: dep, spec: depApp.slotPoints[slotName] };
    }
  }
  return null;
}

export function checkDeclaredSlots(pkg, appKey, allowExperimental, targetManifests = new Map()) {
  const app = pkg?.[appKey];
  if (!isObject(app) || !Array.isArray(app.slots)) return [];
  const experimental = new Set(Array.isArray(app.experimental) ? app.experimental.filter((item) => typeof item === "string") : []);
  const permissions = new Set(Array.isArray(app.permissions) ? app.permissions.filter((item) => typeof item === "string") : []);
  const issues = [];
  app.slots.forEach((slot, index) => {
    if (typeof slot !== "string" || slot.trim() === "") return;
    if (HOST_SLOTS.includes(slot)) return;
    if (Object.hasOwn(SLOTS, slot)) {
      if (SLOTS[slot].builtinOnly === true) {
        issues.push({
          path: `${appKey}.slots[${index}]`,
          code: "builtin-only-slot",
          message: `"${slot}" is reserved for Fuyu's built-in features and does not render for third-party plugins; use the "island.surface/v1" service instead`,
        });
        return;
      }
      if (SLOTS[slot].experimental === true && !(allowExperimental && experimental.has(slot))) {
        issues.push({
          path: `${appKey}.slots[${index}]`,
          code: "experimental",
          message: `"${slot}" is an experimental slot and requires ${appKey}.experimental to include "${slot}"`,
        });
      }
      return;
    }
    if (allowExperimental && experimental.has(slot)) return;
    if (SERVICE_NAME.test(slot)) {
      const target = findTargetSlotPoint(slot, pkg, appKey, targetManifests);
      if (target) {
        if (typeof target.spec.permission === "string" && target.spec.permission && !permissions.has(target.spec.permission)) {
          issues.push({
            path: `${appKey}.permissions`,
            code: "slot-point-permission",
            message: `slot "${slot}" (from ${target.owner}) requires "${target.spec.permission}" in ${appKey}.permissions`,
          });
        }
        return;
      }
    }
    issues.push({
      path: `${appKey}.slots[${index}]`,
      code: "unknown-slot",
      message: `"${slot}" is not a known slot (known slots: ${KNOWN_SLOTS.join(", ")}) and was not found in requires / enhances target fuyu.slotPoints`,
    });
  });
  return issues;
}

export function checkDependencyCycles(pkg, appKey, targetManifests = new Map()) {
  if (!isObject(pkg) || typeof pkg.name !== "string" || !isObject(pkg[appKey])) return [];
  const rootName = pkg.name;
  const app = pkg[appKey];
  const issues = [];
  const reported = new Set();

  const findCycleFrom = (startDep, stack) => {
    if (startDep === rootName) return [...stack, rootName];
    if (stack.includes(startDep)) return [...stack.slice(stack.indexOf(startDep)), startDep];
    const depPkg = targetManifests.get(startDep);
    if (!depPkg) return null;
    for (const nextDep of dependencyNamesOf(depPkg, appKey)) {
      if (nextDep === startDep) continue;
      const cycle = findCycleFrom(nextDep, [...stack, startDep]);
      if (cycle) return cycle;
    }
    return null;
  };

  for (const field of ["requires", "enhances"]) {
    if (!isObject(app[field])) continue;
    for (const dep of Object.keys(app[field])) {
      if (dep === rootName) continue;
      const cycle = findCycleFrom(dep, [rootName]);
      if (cycle && !reported.has(`${field}:${dep}`)) {
        reported.add(`${field}:${dep}`);
        issues.push({
          path: `${appKey}.${field}.${dep}`,
          code: "cyclic-dependency",
          message: `cyclic plugin dependency detected: ${cycle.join(" -> ")}`,
        });
      }
    }
  }
  return issues;
}
