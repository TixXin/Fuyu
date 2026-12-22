import { existsSync, readdirSync, readFileSync, realpathSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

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

const SERVICE_NAME = /^[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*)*\/v[1-9][0-9]{0,3}$/;
const SLOT_PROP_NAME = /^[A-Za-z_$][A-Za-z0-9_$]{0,63}$/;
const FORBIDDEN_PROP_NAMES = new Set(["__proto__", "constructor", "prototype"]);
export const SURFACES = new Set(["island", "desktop", "settings", "plugin-window", "side-dock", "clipboard"]);
export const RESERVED_HOST_SCOPES = new Set([
  "settings",
  "island",
  "plugin-window",
  "desktop",
  "side-dock",
  "clipboard",
  "tray-menu",
  "builtin",
]);
const KINDS = new Set(["list", "single"]);
const ACCEPTS = new Set(["view", "react"]);
export const BUILTIN_SLOTS = new Set([
  "island.page/v1",
  "island.header/v1",
  "island.collapsed/v1",
  "island.collapsed-center/v1",
  "island.widget/v1",
  "desktop.widget/v1",
  "island.alert/v1",
  "island.notice/v1",
  "island.line/v1",
  "island.side/v1",
  "island.overlay/v1",
  "island.runner/v1",
  "island.dev/v1",
  "side-dock.action/v1",
  "settings.category/v1",
  "settings.section/v1",
  "settings.runner/v1",
  "settings.layout/v1",
  "plugin-window.view/v1",
  "tray-menu.card/v1",
]);
export const LEGACY_GRANTS = Object.freeze({
  "desktop.widget/v1": Object.freeze(["@fuyu/base-desktop-widgets"]),
  "side-dock.action/v1": Object.freeze(["@fuyu/base-side-dock"]),
});
const SCHEMA_FIELDS = new Set([
  "type", "properties", "required", "items", "enum", "const", "minLength",
  "maxLength", "minimum", "maximum", "minItems", "maxItems", "additionalProperties", "description",
]);
const SCHEMA_TYPES = new Set(["object", "array", "string", "number", "integer", "boolean", "null"]);
export const KNOWN_PERMISSIONS = new Set([
  "approvals:read", "approvals:decide", "approvals:submit",
  "system:read", "system:audio", "system:display", "system:power", "system:apps", "system:radio",
  "pointer:region", "pointer:global", "computer:read", "computer:control",
  "input:simulate", "mcp:client", "selection:read",
  "windows:read", "windows:write", "windows:above-fullscreen",
  "notifications:show", "desktop:bounds", "desktop:layout", "desktop:media", "settings:desktop-widgets",
  "clipboard:rich", "clipboard:read", "capture:screen", "ocr:read", "drag:files",
  "biometrics:authenticate", "agents:transcript",
  "island:surface-elevated", "island:surface-force-reveal", "island:surface-status", "island:surface-urgent-page",
]);

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function scopeOf(pluginName) {
  if (typeof pluginName !== "string") return null;
  const match = /^@([a-z0-9][a-z0-9._~-]*)\/[^/]+$/.exec(pluginName);
  return match ? match[1] : null;
}

function isReservedScope(scope) {
  if (typeof scope !== "string" || !scope) return false;
  const lower = scope.toLowerCase();
  return RESERVED_HOST_SCOPES.has(lower) || RESERVED_HOST_SCOPES.has(lower.split(".")[0]);
}

function slotScopeOf(slotName) {
  if (typeof slotName !== "string" || !SERVICE_NAME.test(slotName)) return null;
  const slash = slotName.indexOf("/");
  const dot = slotName.indexOf(".");
  return dot > 0 && dot < slash ? slotName.slice(0, dot) : null;
}

function ownsSlotPoint(pluginName, slotName) {
  const scope = scopeOf(pluginName);
  if (!scope || !/^[a-z][a-z0-9-]*$/.test(scope) || isReservedScope(scope)) return false;
  if (scope === "fuyu" && Array.isArray(LEGACY_GRANTS[slotName]) && LEGACY_GRANTS[slotName].includes(pluginName)) return true;
  if (BUILTIN_SLOTS.has(slotName)) return false;
  const slotScope = slotScopeOf(slotName);
  if (!slotScope || isReservedScope(slotScope)) return false;
  return scope === slotScope;
}

function validMetaSchema(node, depth = 0) {
  if (!isObject(node) || depth > 6) return false;
  if (Buffer.byteLength(JSON.stringify(node), "utf8") > 16 * 1024) return false;
  for (const key of Object.keys(node)) {
    if (!SCHEMA_FIELDS.has(key)) return false;
  }
  if (node.type !== undefined) {
    const types = Array.isArray(node.type) ? node.type : [node.type];
    if (types.length === 0 || !types.every((item) => typeof item === "string" && SCHEMA_TYPES.has(item))) return false;
  }
  if (node.properties !== undefined) {
    if (!isObject(node.properties) || Object.keys(node.properties).length > 64) return false;
    for (const sub of Object.values(node.properties)) {
      if (!validMetaSchema(sub, depth + 1)) return false;
    }
  }
  if (node.items !== undefined && !validMetaSchema(node.items, depth + 1)) return false;
  if (node.additionalProperties !== undefined && typeof node.additionalProperties !== "boolean" && !validMetaSchema(node.additionalProperties, depth + 1)) {
    return false;
  }
  return true;
}

function readPkgFile(file) {
  if (!existsSync(file)) return null;
  try {
    const parsed = JSON.parse(readFileSync(file, "utf8"));
    return isObject(parsed) && typeof parsed.name === "string" ? parsed : null;
  } catch {
    return null;
  }
}

function depsOfPkg(pkg) {
  const fuyu = isObject(pkg?.fuyu) ? pkg.fuyu : {};
  const out = new Set();
  for (const field of ["requires", "enhances"]) {
    if (!isObject(fuyu[field])) continue;
    for (const dep of Object.keys(fuyu[field])) {
      if (typeof dep === "string" && dep) out.add(dep);
    }
  }
  return [...out];
}

function readSiblingCandidate(parentDir, dep) {
  const parts = dep.split("/");
  const candidates = [join(parentDir, ...parts, "package.json")];
  if (parts.length === 2 && parts[0].startsWith("@")) {
    candidates.push(join(parentDir, parts[1], "package.json"));
  }
  for (const file of candidates) {
    const found = readPkgFile(file);
    if (found && found.name === dep) return found;
  }
  return null;
}

function collectCatalog(nextVersion, provided, directDeps) {
  const catalog = new Map();
  const hasProvided = provided !== null && provided !== undefined;
  if (provided instanceof Map) {
    for (const [name, pkg] of provided.entries()) {
      if (isObject(pkg)) catalog.set(name, pkg);
    }
  } else if (isObject(provided)) {
    for (const [name, pkg] of Object.entries(provided)) {
      if (isObject(pkg)) catalog.set(name, pkg);
    }
  }
  if (!directDeps.length || !nextVersion?.dir) return catalog;
  const resolvedRoot = resolve(nextVersion.dir);
  const selfPkg = readPkgFile(join(resolvedRoot, "package.json"));
  if (selfPkg) catalog.set(selfPkg.name, selfPkg);
  if (hasProvided) return catalog;
  const parentDir = dirname(resolvedRoot);
  if (isTempRoot(parentDir)) return catalog;
  let scannedSiblings = false;
  const queue = [...directDeps];
  const visited = new Set(selfPkg ? [selfPkg.name] : []);
  while (queue.length > 0) {
    const dep = queue.shift();
    if (!dep || visited.has(dep)) continue;
    visited.add(dep);
    let depPkg = catalog.get(dep) ?? null;
    if (!depPkg) {
      depPkg = readSiblingCandidate(parentDir, dep);
      if (depPkg) catalog.set(dep, depPkg);
    }
    if (!depPkg && !scannedSiblings) {
      scannedSiblings = true;
      let siblings = [];
      try {
        siblings = readdirSync(parentDir, { withFileTypes: true });
      } catch {}
      if (siblings.length <= MAX_SIBLING_SCAN) {
        for (const entry of siblings) {
          if (!entry.isDirectory() || entry.name === "node_modules" || entry.name.startsWith(".")) continue;
          const pkg = readPkgFile(join(parentDir, entry.name, "package.json"));
          if (pkg && !catalog.has(pkg.name)) catalog.set(pkg.name, pkg);
        }
      }
      depPkg = catalog.get(dep) ?? null;
    }
    if (depPkg) {
      for (const nested of depsOfPkg(depPkg)) {
        if (!visited.has(nested)) queue.push(nested);
      }
    }
  }
  return catalog;
}

export function slotAndCycleChecks(nextVersion, add, providedManifests = null) {
  const facts = nextVersion.facts;
  const selfScope = scopeOf(facts.name);
  if (selfScope && isReservedScope(selfScope)) {
    add("red", "manifest", "插件名称使用了宿主保留作用域", { file: "package.json", detail: facts.name });
  }
  const rawDefs = facts.slotPointDefs;
  if (rawDefs !== undefined && rawDefs !== null) {
    if (!isObject(rawDefs)) {
      add("red", "manifest", "fuyu.slotPoints 格式不合法", { file: "package.json", detail: "slotPoints must be an object" });
    } else {
      const entries = Object.entries(rawDefs);
      if (entries.length > 16) {
        add("red", "manifest", "fuyu.slotPoints 数量超过上限（最多 16 个）", { file: "package.json", detail: String(entries.length) });
      }
      for (const [slotName, spec] of entries) {
        if (!SERVICE_NAME.test(slotName)) {
          add("red", "manifest", "fuyu.slotPoints 插槽名称格式不合法", { file: "package.json", detail: slotName });
          continue;
        }
        if (!ownsSlotPoint(facts.name, slotName)) {
          add("red", "manifest", "fuyu.slotPoints 声明了非自身作用域或未授权的插槽名", { file: "package.json", detail: slotName });
        }
        if (!isObject(spec) || typeof spec.surface !== "string" || !SURFACES.has(spec.surface)) {
          add("red", "manifest", "fuyu.slotPoints 缺少合法的 surface 表面声明", { file: "package.json", detail: slotName });
          continue;
        }
        if (spec.kind !== undefined && !KINDS.has(spec.kind)) {
          add("red", "manifest", "fuyu.slotPoints.kind 不合法", { file: "package.json", detail: slotName });
        }
        if (spec.perPlugin !== undefined && (!Number.isInteger(spec.perPlugin) || spec.perPlugin < 1 || spec.perPlugin > 64)) {
          add("red", "manifest", "fuyu.slotPoints.perPlugin 超出允许范围（1-64）", { file: "package.json", detail: slotName });
        }
        if (spec.accepts !== undefined && (!Array.isArray(spec.accepts) || spec.accepts.length === 0 || !spec.accepts.every((m) => ACCEPTS.has(m)))) {
          add("red", "manifest", "fuyu.slotPoints.accepts 不合法", { file: "package.json", detail: slotName });
        }
        if (spec.meta !== undefined && !validMetaSchema(spec.meta)) {
          add("red", "manifest", "fuyu.slotPoints.meta JSON Schema 不合规", { file: "package.json", detail: slotName });
        }
        if (
          spec.props !== undefined &&
          (!Array.isArray(spec.props) ||
            spec.props.length > 32 ||
            !spec.props.every((p) => typeof p === "string" && SLOT_PROP_NAME.test(p) && !FORBIDDEN_PROP_NAMES.has(p)))
        ) {
          add("red", "manifest", "fuyu.slotPoints.props 白名单不合法或包含原型污染属性", { file: "package.json", detail: slotName });
        }
        if (spec.permission !== undefined && spec.permission !== null && (typeof spec.permission !== "string" || !KNOWN_PERMISSIONS.has(spec.permission))) {
          add("red", "manifest", "fuyu.slotPoints.permission 引用了未知权限", { file: "package.json", detail: `${slotName}: ${String(spec.permission)}` });
        }
      }
    }
  }

  const directDeps = [...new Set([...facts.requires, ...facts.enhances])];
  const catalog = collectCatalog(nextVersion, providedManifests, directDeps);

  if (facts.name && directDeps.includes(facts.name)) {
    add("red", "manifest", "插件依赖不能指向自身（自循环依赖）", { file: "package.json", detail: facts.name });
  }

  if (facts.name) {
    const findCycle = (dep, stack) => {
      if (dep === facts.name) return [...stack, facts.name];
      if (stack.includes(dep)) return [...stack.slice(stack.indexOf(dep)), dep];
      const depPkg = catalog.get(dep);
      if (!depPkg) return null;
      for (const nextDep of depsOfPkg(depPkg)) {
        if (nextDep === dep) continue;
        const found = findCycle(nextDep, [...stack, dep]);
        if (found) return found;
      }
      return null;
    };
    for (const dep of directDeps) {
      if (dep === facts.name) continue;
      const cycle = findCycle(dep, [facts.name]);
      if (cycle) {
        add("red", "manifest", "检测到插件循环依赖", { file: "package.json", detail: cycle.join(" -> ") });
      }
    }
  }

  const experimental = new Set(facts.experimental);
  const grantedPerms = new Set(facts.permissions);
  const ownPoints = isObject(rawDefs) ? rawDefs : {};
  const hasExplicitCatalog = providedManifests !== null && providedManifests !== undefined;
  for (const slot of facts.slots) {
    if (BUILTIN_SLOTS.has(slot) || experimental.has(slot) || (Object.hasOwn(ownPoints, slot) && ownsSlotPoint(facts.name, slot))) continue;
    let matchedSpec = null;
    let hasUnresolvedMatchingScope = false;
    for (const dep of directDeps) {
      const depPkg = catalog.get(dep);
      if (depPkg) {
        if (isObject(depPkg.fuyu?.slotPoints) && Object.hasOwn(depPkg.fuyu.slotPoints, slot) && ownsSlotPoint(dep, slot)) {
          matchedSpec = depPkg.fuyu.slotPoints[slot];
          break;
        }
      } else if (!hasExplicitCatalog) {
        const depScope = scopeOf(dep);
        const slotScope = slotScopeOf(slot);
        if ((depScope && !isReservedScope(depScope) && depScope === slotScope) || LEGACY_GRANTS[slot]?.includes(dep)) {
          hasUnresolvedMatchingScope = true;
        }
      }
    }
    if (matchedSpec) {
      if (typeof matchedSpec.permission === "string" && matchedSpec.permission && !grantedPerms.has(matchedSpec.permission)) {
        add("red", "manifest", "fuyu.slots 引用的目标插槽要求额外权限但未在 fuyu.permissions 声明", {
          file: "package.json",
          detail: `${slot} (${matchedSpec.permission})`,
        });
      }
      continue;
    }
    if (!hasUnresolvedMatchingScope) {
      add("red", "manifest", "fuyu.slots 引用了未知且未在 requires / enhances 目标清单声明的插槽", { file: "package.json", detail: slot });
    }
  }
}
