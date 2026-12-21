import { SOURCE } from "./sources-key.mjs";
import { serviceError } from "./services.mjs";

export const TIERS = ["all", "main", "restricted", "worker", "process"];
export const LAYERS = Object.freeze(["essential", "foundation", "official", "third-party"]);
export const WORKER_DOMAINS = Object.freeze(["official", "third-party"]);
export const MAIN_HOST_OFFICIAL_PACKAGES = Object.freeze([]);
export const TIER = Symbol.for("fuyu.plugin-tier");
export const RESTRICTED_REASON = "installed by hand, so it runs in the restricted plugin host";
export const UNAVAILABLE = ["windows", "island", "settings", "activities", "mcp", "tray", "uri", "process"];
export const RESTRICTED_BLOCKED_SERVICES = Object.freeze([
  "accounts/v1",
  "agents.control/v1",
  "agents.transcript/v1",
  "approvals/v1",
  "biometrics/v1",
  "capture/v1",
  "computer-control/v1",
  "desktop.canvas/v1",
  "drag/v1",
  "input/v1",
  "island.surface/v1",
  "macos-widgets/v1",
  "mcp.client/v1",
  "mobile-grants/v1",
  "notifications/v1",
  "pointer-monitor/v1",
  "secrets/v1",
  "selection/v1",
  "settings.kv/v1",
  "windows.manage/v1",
]);
export const RESTRICTED_BLOCKED_SERVICE_SET = new Set(RESTRICTED_BLOCKED_SERVICES);

export function restrictedServiceError(service) {
  return serviceError("forbidden", `a plugin installed by hand cannot access ${service}; install it from the market or trust it on the plugins page`, { service });
}

export function unavailableError(name) {
  return serviceError("restricted", `a plugin installed by hand cannot use ctx.${name}; install it from the market or trust it on the plugins page`, { capability: name });
}

export function restrictedEntry(options) {
  if (options === null || typeof options !== "object") return false;
  if (options.trusted === true) return false;
  if (options.source === "manual") return options.verified !== true;
  if (options.source === "market") return options.unreviewed === true;
  return false;
}

function matchesOnly(id, onlyPlugin) {
  if (!onlyPlugin) return true;
  if (onlyPlugin instanceof Set) return onlyPlugin.has(id);
  if (Array.isArray(onlyPlugin)) return onlyPlugin.includes(id);
  return id === onlyPlugin;
}

export function isFoundationPackageId(id) {
  return typeof id === "string" && id.startsWith("@fuyu/base-");
}

export function isVerifiedOfficialOption(options) {
  if (options === null || typeof options !== "object" || restrictedEntry(options)) return false;
  const meta = options[SOURCE];
  if (meta?.rejected) return false;
  const source = meta?.source ?? options.source;
  const verifiedSource = (source === "market" && options.unreviewed !== true) || (source === "manual" && options.verified === true);
  if (!verifiedSource) return false;
  const id = typeof options.id === "string" ? options.id : typeof meta?.package === "string" ? meta.package : "";
  if (!id.startsWith("@fuyu/")) return false;
  if (meta) return meta.official === true && (typeof meta.package !== "string" || meta.package === id);
  return options.official === true;
}

export function workerDomainOf(options) {
  return isVerifiedOfficialOption(options) ? "official" : "third-party";
}

export function isMainHostOfficialAllowed(options, allowlist = MAIN_HOST_OFFICIAL_PACKAGES) {
  if (!isVerifiedOfficialOption(options) || !allowlist) return false;
  const meta = options[SOURCE];
  const id = typeof options.id === "string" ? options.id : typeof meta?.package === "string" ? meta.package : "";
  if (!id) return false;
  if (allowlist instanceof Set) return allowlist.has(id);
  if (Array.isArray(allowlist)) return allowlist.includes(id);
  for (const item of allowlist) if (item === id) return true;
  return false;
}

export function layerOf(options) {
  if (options?.kind === "essential") return "essential";
  if (options?.kind === "builtin") return options.layer === "foundation" ? "foundation" : "official";
  if (isVerifiedOfficialOption(options)) {
    const id = typeof options.id === "string" ? options.id : options[SOURCE]?.package;
    return isFoundationPackageId(id) || options[SOURCE]?.layer === "foundation" ? "foundation" : "official";
  }
  return "third-party";
}

function canRunInSubTier(options, tier, hasExplicitFilter) {
  if (restrictedEntry(options)) return false;
  const layer = layerOf(options);
  if (layer === "essential" || options?.kind === "builtin") return false;
  if (tier === "process") return true;
  const explicitIso = options?.isolation ?? options?.[SOURCE]?.isolation ?? null;
  if (!hasExplicitFilter && explicitIso === "process") return false;
  return true;
}

export function withTier(
  entries,
  tier,
  onlyPlugin = null,
  { enableWorkerPool = true, mainHostOfficialAllowlist = MAIN_HOST_OFFICIAL_PACKAGES } = {},
) {
  if (!Array.isArray(entries) || tier === "all") return entries;
  if (tier === "restricted") return entries.filter((options) => restrictedEntry(options) && matchesOnly(options?.id, onlyPlugin));
  if (tier === "worker" || tier === "process") {
    return entries.filter((options) => canRunInSubTier(options, tier, Boolean(onlyPlugin)) && matchesOnly(options?.id, onlyPlugin));
  }
  return entries.map((options) => {
    if (restrictedEntry(options)) return { ...options, [TIER]: "restricted" };
    const layer = layerOf(options);
    if (layer === "essential" || options?.kind === "builtin") return options;
    const meta = options?.[SOURCE];
    if (meta?.rejected) return options;
    const hasHost = Boolean(meta?.host || options?.host || (!options?.source && options?.name));
    if (!hasHost) return options;
    const explicitIso = options?.isolation ?? meta?.isolation ?? null;
    if (explicitIso === "process") return { ...options, [TIER]: "process" };
    if (!enableWorkerPool) return options;
    if (explicitIso !== "worker" && isMainHostOfficialAllowed(options, mainHostOfficialAllowlist)) return options;
    return { ...options, [TIER]: "worker" };
  });
}

export function serializeWorkerEntry(entry) {
  const raw = entry?.options;
  if (!raw || typeof raw !== "object") return null;
  const plain = {};
  for (const [k, v] of Object.entries(raw)) {
    if (typeof v !== "function" && typeof v !== "symbol") plain[k] = v;
  }
  return {
    options: plain,
    sourceMeta: raw[SOURCE] ?? null,
  };
}

export function hydrateWorkerEntries(items) {
  const out = [];
  for (const item of Array.isArray(items) ? items : []) {
    const spec = item?.entrySpec;
    if (!spec?.options?.id || !spec?.options?.name) continue;
    out.push({
      ...spec.options,
      ...(spec.sourceMeta ? { [SOURCE]: spec.sourceMeta } : {}),
    });
  }
  return out;
}
