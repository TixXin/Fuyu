import { resolve } from "node:path";
import { EXPERIMENTAL_MODULES, EXPERIMENTAL_SERVICES, HOST_SLOTS, INJECTABLE, SERVICE_NAME, SLOTS } from "@fuyu/plugin-base/protocol";
import { isValidRange, satisfies, validateExtensionValue } from "@fuyu/plugin-manifest";
import { review } from "@fuyu/plugin-review";
import { APP_ENGINE, APP_LATEST_VERSION } from "./app/engines.mjs";
import { checkAssets } from "./assetsCheck.mjs";
import { build, readManifest } from "./build.mjs";
import { checkCompat, stableNames, usedFeatures } from "./compat.mjs";
import { BuildError } from "./errors.mjs";
import { explainIssue } from "./issue-codes.mjs";
import { lintListing } from "./lint.mjs";
import { readSources } from "./lint/source.mjs";
import { createScratch, snapshotDirectory } from "./sources.mjs";
import { SYSTEM_SERVICE_NAMES, checkSystemServices } from "./systemServices.mjs";
import { checkCommandViews } from "./commandViews.mjs";
import { checkProcess } from "./processCheck.mjs";
import { checkKeyBindings } from "./lint/keys.mjs";
import { checkSeamInject } from "./seamInject.mjs";

const KNOWN_SLOTS = Object.freeze([...Object.keys(SLOTS), ...HOST_SLOTS]);
const KNOWN_INJECT_SET = new Set(INJECTABLE);
const STILL_EXPERIMENTAL = new Set([...EXPERIMENTAL_SERVICES, ...Object.values(EXPERIMENTAL_MODULES)]);
const STABLE_NAMES = new Set([...stableNames(), ...Object.keys(SLOTS).filter((slot) => SLOTS[slot].experimental !== true)].filter((name) => !STILL_EXPERIMENTAL.has(name)));
const DECLARED_DEPENDENCY = /^(?:dependencies|optionalDependencies|peerDependencies|devDependencies): /;

function isExperimental(finding) {
  return finding.check === "manifest" && finding.file === "package.json" && finding.message.includes("fuyu.experimental");
}

function fromFinding(finding) {
  return {
    code: `review:${finding.check}`,
    file: finding.file,
    line: finding.line,
    message: finding.detail ? `${finding.message}: ${finding.detail}` : finding.message,
  };
}

function safeReadManifest(dir) {
  try {
    return readManifest(dir);
  } catch {
    return null;
  }
}

function checkInterfaces(pkg, appKey, allowExperimental) {
  const app = pkg?.[appKey];
  if (!app || typeof app !== "object" || Array.isArray(app)) return [];
  const experimental = new Set(Array.isArray(app.experimental) ? app.experimental.filter((item) => typeof item === "string") : []);
  const issues = [];
  if (Array.isArray(app.slots)) {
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
        if (SLOTS[slot].experimental === true) {
          if (allowExperimental && experimental.has(slot)) return;
          issues.push({
            path: `${appKey}.slots[${index}]`,
            code: "experimental",
            message: `"${slot}" is an experimental slot and requires ${appKey}.experimental to include "${slot}"`,
          });
        }
        return;
      }
      if (allowExperimental && experimental.has(slot)) return;
      issues.push({
        path: `${appKey}.slots[${index}]`,
        code: "unknown-slot",
        message: `"${slot}" is not a known slot (known slots: ${KNOWN_SLOTS.join(", ")})`,
      });
    });
  }
  for (const field of ["provides", "replaces"]) {
    const list = app[field];
    if (!Array.isArray(list)) continue;
    list.forEach((name, index) => {
      if (typeof name !== "string" || name.trim() === "") return;
      if (SERVICE_NAME.test(name)) return;
      issues.push({
        path: `${appKey}.${field}[${index}]`,
        code: "service-name",
        message: `"${name}" is not a valid service name (expected <name>/v<version>, e.g. "timers/v1")`,
      });
    });
  }
  if (app.inject && typeof app.inject === "object" && !Array.isArray(app.inject)) {
    for (const kind of ["required", "optional"]) {
      const list = app.inject[kind];
      if (!Array.isArray(list)) continue;
      list.forEach((name, index) => {
        if (typeof name !== "string" || name.trim() === "") return;
        if (EXPERIMENTAL_SERVICES.includes(name)) {
          if (allowExperimental && experimental.has(name)) return;
          issues.push({
            path: `${appKey}.inject.${kind}[${index}]`,
            code: "experimental",
            message: `"${name}" is an experimental service and requires ${appKey}.experimental to include "${name}"`,
          });
          return;
        }
        if (SERVICE_NAME.test(name) || KNOWN_INJECT_SET.has(name)) return;
        if (allowExperimental && experimental.has(name)) return;
        issues.push({
          path: `${appKey}.inject.${kind}[${index}]`,
          code: "service-name",
          message: `"${name}" is not a valid service name (expected <name>/v<version> such as "timers/v1", or one of ${INJECTABLE.join(", ")})`,
        });
      });
    }
  }
  if (app.extensionPoints && typeof app.extensionPoints === "object" && !Array.isArray(app.extensionPoints) && app.contributes && typeof app.contributes === "object" && !Array.isArray(app.contributes)) {
    for (const [pointName, items] of Object.entries(app.contributes)) {
      const schema = app.extensionPoints[pointName]?.schema;
      if (!schema || !Array.isArray(items)) continue;
      items.forEach((item, index) => {
        const res = validateExtensionValue(schema, item, `${appKey}.contributes.${pointName}[${index}]`);
        if (!res.ok) {
          issues.push({
            path: `${appKey}.contributes.${pointName}[${index}]`,
            code: "contributes-entry",
            message: res.errors.map((err) => err.message).join("; "),
          });
        }
      });
    }
  }
  return issues;
}

function checkModules(modules, pkg, appKey, allowExperimental) {
  const app = pkg?.[appKey];
  const experimental = new Set(Array.isArray(app?.experimental) ? app.experimental : []);
  return modules
    .filter((specifier) => Object.hasOwn(EXPERIMENTAL_MODULES, specifier))
    .filter((specifier) => !(allowExperimental && experimental.has(EXPERIMENTAL_MODULES[specifier])))
    .map((specifier) => ({
      path: `${appKey}.experimental`,
      code: "experimental",
      message: `window code imports "${specifier}", which is experimental and requires ${appKey}.experimental to include "${EXPERIMENTAL_MODULES[specifier]}"`,
    }));
}

function checkStableExperimental(pkg, appKey) {
  const list = pkg?.[appKey]?.experimental;
  if (!Array.isArray(list)) return [];
  return list.flatMap((name, index) =>
    STABLE_NAMES.has(name)
      ? [{ path: `${appKey}.experimental[${index}]`, code: "not-experimental", message: `"${name}" is not experimental: remove it from ${appKey}.experimental, since the market refuses a version that lists anything there` }]
      : [],
  );
}

function checkAccounts(pkg, appKey) {
  const app = pkg?.[appKey];
  const inject = app?.inject && typeof app.inject === "object" ? [app.inject.required, app.inject.optional].flatMap((list) => (Array.isArray(list) ? list : [])) : [];
  if (!inject.includes("accounts/v1") || (Array.isArray(app.network) && app.network.length > 0)) return [];
  return [
    {
      path: `${appKey}.network`,
      code: "accounts-network",
      message: `accounts/v1 only signs in and sends requests to hosts in ${appKey}.network: list the provider's sign-in and token hosts and the API hosts there`,
    },
  ];
}

const NON_REPLACEABLE = new Set(["agents.control/v1", "agents.transcript/v1", "approvals/v1", "biometrics/v1", "capture/v1", "computer-control/v1", "drag/v1", "input/v1", "intents/v1", "island.surface/v1", "mcp.client/v1", "mobile-grants/v1", "ocr/v1", "pointer-monitor/v1", "sound/v1", "system-control/v1"]);
const SYSTEM_WRITE_RULES = [
  { permission: "system:audio", pattern: /\.\s*(?:setVolume|setMuted|setAudioOutput)\s*\(/, label: "audio control" },
  { permission: "system:display", pattern: /\.\s*setBrightness\s*\(/, label: "display brightness control" },
  { permission: "system:power", pattern: /\.\s*(?:setKeepAwake|power)\s*\(/, label: "keep-awake or power control" },
  { permission: "system:radio", pattern: /\.\s*setRadio\s*\(/, label: "Bluetooth or Wi-Fi switching" },
  { permission: "system:apps", pattern: /\.\s*(?:launchApp|trimMemoryApps)\s*\(/, label: "app launch or memory trim" },
];

function checkPrivilegedServices(dir, pkg, appKey) {
  const app = pkg?.[appKey];
  if (!app || typeof app !== "object" || Array.isArray(app)) return { errors: [], warnings: [] };
  const errors = [];
  const warnings = [];
  const replaces = Array.isArray(app.replaces) ? app.replaces : [];
  replaces.forEach((name, index) => {
    if (NON_REPLACEABLE.has(name) && !SYSTEM_SERVICE_NAMES.includes(name)) {
      errors.push({
        path: `${appKey}.replaces[${index}]`,
        code: "non-replaceable",
        message: `"${name}" cannot be replaced by a third-party plugin`,
      });
    }
  });
  const inject = app.inject && typeof app.inject === "object" ? [app.inject.required, app.inject.optional].flatMap((list) => (Array.isArray(list) ? list : [])) : [];
  const permissions = Array.isArray(app.permissions) ? app.permissions : [];
  const sources = readSources(dir).join("\n");
  const usesApprovals = /\bapprovalsV1\b|["']approvals\/v1["']/.test(sources);
  const injectsApprovals = inject.includes("approvals/v1");
  if (usesApprovals && !injectsApprovals) {
    errors.push({
      path: `${appKey}.inject`,
      code: "approvals-inject",
      message: `code uses approvals/v1: add "approvals/v1" to ${appKey}.inject.required or ${appKey}.inject.optional`,
    });
  }
  if ((usesApprovals || injectsApprovals) && !permissions.includes("approvals:read")) {
    errors.push({
      path: `${appKey}.permissions`,
      code: "approvals-permission",
      message: `using approvals/v1 requires "approvals:read" in ${appKey}.permissions`,
    });
  }
  if (usesApprovals && /\.\s*decide\s*\(/.test(sources) && !permissions.includes("approvals:decide")) {
    warnings.push({
      path: `${appKey}.permissions`,
      code: "approvals-decide-permission",
      message: `code calls decide() alongside approvals/v1: add "approvals:decide" to ${appKey}.permissions if this plugin decides agent approvals`,
    });
  }
  if (usesApprovals && /\.\s*submit\s*\(/.test(sources) && !permissions.includes("approvals:submit")) {
    warnings.push({
      path: `${appKey}.permissions`,
      code: "approvals-submit-permission",
      message: `code calls submit() alongside approvals/v1: add "approvals:submit" to ${appKey}.permissions if this plugin puts approvals on the island`,
    });
  }
  const usesSystemControl = /\bsystemControlV1\b|["']system-control\/v1["']/.test(sources);
  const injectsSystemControl = inject.includes("system-control/v1");
  if (usesSystemControl && !injectsSystemControl) {
    errors.push({
      path: `${appKey}.inject`,
      code: "system-control-inject",
      message: `code uses system-control/v1: add "system-control/v1" to ${appKey}.inject.required or ${appKey}.inject.optional`,
    });
  }
  if ((usesSystemControl || injectsSystemControl) && !permissions.includes("system:read")) {
    errors.push({
      path: `${appKey}.permissions`,
      code: "system-control-permission",
      message: `using system-control/v1 requires "system:read" in ${appKey}.permissions`,
    });
  }
  if (usesSystemControl) {
    for (const rule of SYSTEM_WRITE_RULES) {
      if (rule.pattern.test(sources) && !permissions.includes(rule.permission)) {
        warnings.push({
          path: `${appKey}.permissions`,
          code: "system-control-write-permission",
          message: `code calls ${rule.label} via system-control/v1: add "${rule.permission}" to ${appKey}.permissions`,
        });
      }
    }
  }
  const usesComputerControl = /\bcomputerControlV1\b|["']computer-control\/v1["']/.test(sources);
  const injectsComputerControl = inject.includes("computer-control/v1");
  if (usesComputerControl && !injectsComputerControl) {
    errors.push({
      path: `${appKey}.inject`,
      code: "computer-control-inject",
      message: `code uses computer-control/v1: add "computer-control/v1" to ${appKey}.inject.required or ${appKey}.inject.optional`,
    });
  }
  if ((usesComputerControl || injectsComputerControl) && !permissions.includes("computer:read") && !permissions.includes("computer:control")) {
    errors.push({
      path: `${appKey}.permissions`,
      code: "computer-control-permission",
      message: `using computer-control/v1 requires "computer:read" in ${appKey}.permissions`,
    });
  }
  if (usesComputerControl && /\.\s*act\s*\(/.test(sources) && !permissions.includes("computer:control")) {
    warnings.push({
      path: `${appKey}.permissions`,
      code: "computer-control-act-permission",
      message: `code calls act() via computer-control/v1: add "computer:control" to ${appKey}.permissions`,
    });
  }
  const usesInput = /\binputV1\b|["']input\/v1["']/.test(sources);
  if (usesInput && !inject.includes("input/v1")) {
    errors.push({ path: `${appKey}.inject`, code: "input-inject", message: `code uses input/v1: add "input/v1" to ${appKey}.inject.required or ${appKey}.inject.optional` });
  }
  if ((usesInput || inject.includes("input/v1")) && !permissions.includes("input:simulate")) {
    errors.push({ path: `${appKey}.permissions`, code: "input-permission", message: `using input/v1 requires "input:simulate" in ${appKey}.permissions` });
  }
  const usesMcpClient = /\bmcpClientV1\b|["']mcp\.client\/v1["']/.test(sources);
  if (usesMcpClient && !inject.includes("mcp.client/v1")) {
    errors.push({ path: `${appKey}.inject`, code: "mcp-client-inject", message: `code uses mcp.client/v1: add "mcp.client/v1" to ${appKey}.inject.required or ${appKey}.inject.optional` });
  }
  if ((usesMcpClient || inject.includes("mcp.client/v1")) && !permissions.includes("mcp:client")) {
    errors.push({ path: `${appKey}.permissions`, code: "mcp-client-permission", message: `using mcp.client/v1 requires "mcp:client" in ${appKey}.permissions` });
  }
  const usesPointerMonitor = /\bpointerMonitorV1\b|["']pointer-monitor\/v1["']/.test(sources);
  const injectsPointerMonitor = inject.includes("pointer-monitor/v1");
  if (usesPointerMonitor && !injectsPointerMonitor) {
    errors.push({
      path: `${appKey}.inject`,
      code: "pointer-monitor-inject",
      message: `code uses pointer-monitor/v1: add "pointer-monitor/v1" to ${appKey}.inject.required or ${appKey}.inject.optional`,
    });
  }
  if ((usesPointerMonitor || injectsPointerMonitor) && !permissions.includes("pointer:region") && !permissions.includes("pointer:global")) {
    errors.push({
      path: `${appKey}.permissions`,
      code: "pointer-monitor-permission",
      message: `using pointer-monitor/v1 requires "pointer:region" or "pointer:global" in ${appKey}.permissions`,
    });
  }
  const system = checkSystemServices({ app, appKey, inject, permissions, sources });
  errors.push(...system.errors);
  warnings.push(...system.warnings);
  warnings.push(...checkCommandViews({ app, appKey, sources }).warnings);
  return { errors, warnings };
}

function checkEngines(pkg, appKey) {
  const range = pkg?.engines?.[appKey];
  if (!APP_LATEST_VERSION || typeof range !== "string" || !isValidRange(range)) return [];
  if (satisfies(APP_LATEST_VERSION, range, { includePrerelease: true })) return [];
  return [
    {
      path: `engines.${appKey}`,
      code: "engines",
      message: `"${range}" leaves out Fuyu ${APP_LATEST_VERSION}, the newest Fuyu this fuyu-plugin knows, so people on it cannot install this version: write "${APP_ENGINE}" (what create-fuyu-plugin writes) or the oldest Fuyu that has every interface you use; if a newer Fuyu is out, update fuyu-plugin first`,
    },
  ];
}

export async function check(dir, options = {}) {
  const root = resolve(dir);
  const appKey = options.appKey ?? "fuyu";
  const allowExperimental = options.allowExperimental ?? true;
  const errors = [];
  const warnings = [];
  const scratch = createScratch("fuyu-plugin-check-");
  try {
    let built = null;
    let manifest = null;
    let sharedModules = [];
    let namedImports = [];
    try {
      const result = await build(root, { ...options, outDir: scratch.dir("package") });
      warnings.push(...result.warnings);
      built = result.outDir;
      manifest = result.manifest;
      sharedModules = result.sharedModules;
      namedImports = result.namedImports ?? [];
    } catch (error) {
      if (!(error instanceof BuildError)) throw error;
      errors.push({ code: "build", message: error.message }, ...error.issues);
    }
    const source = manifest ?? safeReadManifest(root);
    const compat = checkCompat(source, { appKey, modules: sharedModules, features: usedFeatures(readSources(root).join("\n")), imports: namedImports });
    const privileged = checkPrivilegedServices(root, source, appKey);
    const processes = checkProcess(root, source, appKey);
    const assets = checkAssets(root, source, appKey);
    errors.push(...checkInterfaces(source, appKey, allowExperimental), ...checkModules(sharedModules, source, appKey, allowExperimental), ...checkEngines(source, appKey), ...compat.errors, ...privileged.errors, ...processes.errors, ...assets, ...checkKeyBindings(root));
    warnings.push(...checkAccounts(source, appKey), ...checkStableExperimental(source, appKey), ...compat.warnings, ...privileged.warnings, ...processes.warnings, ...checkSeamInject(root, source, appKey));
    const listing = options.listing ?? "off";
    if (listing !== "off") (listing === "error" ? errors : warnings).push(...lintListing(root, source, { appKey }));
    const report = review({ newDir: snapshotDirectory(root, scratch.dir("source")), newBuilt: built });
    const listed = new Set(report.summary.dependencies.added.map((item) => `${item.name}@${item.versions.join(", ")}`));
    const domains = new Set(warnings.filter((issue) => issue.code === "undeclared-domain").map((issue) => issue.domain));
    const undeclared = new Set(report.summary.network.undeclared);
    const findings = report.findings.filter((finding) => {
      if (finding.check === "release" || finding.check === "nodeApis") return false;
      if (finding.check === "manifest") return finding.tier === "red" && !(allowExperimental && isExperimental(finding));
      if (finding.check === "network") return undeclared.has(finding.detail) && !domains.has(finding.detail);
      if (finding.check !== "dependencies") return true;
      return !listed.has(finding.detail) && !(finding.file === "package.json" && DECLARED_DEPENDENCY.test(finding.detail ?? ""));
    });
    for (const finding of findings) {
      if (finding.tier === "red") errors.push(fromFinding(finding));
      else if (finding.tier === "yellow") warnings.push(fromFinding(finding));
    }
    return { ok: errors.length === 0, errors: errors.map(explainIssue), warnings: warnings.map(explainIssue), findings, manifest };
  } finally {
    scratch.dispose();
  }
}
