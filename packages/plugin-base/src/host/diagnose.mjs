import { isValidRange, satisfies } from "@fuyu/plugin-manifest";
import { DIAGNOSIS } from "../diagnosis.mjs";
import { entryOf } from "./owner.mjs";
import { RESTRICTED_BLOCKED_SERVICE_SET, TIER } from "./peer.mjs";
import { SOURCE } from "./sources.mjs";
import { IMPORT_ERROR, INTERNAL } from "./status.mjs";

export const HOST_PROVIDER = "host";
const ACTIVE = 2;
const DETAIL_LIMIT = 2000;
const RANK = { running: 0, loading: 1, dormant: 1, waiting: 2, failed: 3, "auto-disabled": 3 };

const ERROR_LINE = /^(?:[A-Za-z_$][\w$]*)?Error(?:\s+\[[^\]]+\])?:\s*\S/;

const LOCATION_LINE = /^(?:file:\/\/\S*|\/\S*|[A-Za-z]:[\\/]\S*?)(?:\?\S*)?:\d+(?::\d+)?$/;

function firstLine(text) {
  const value = String(text ?? "");
  const lines = value.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
  if (lines[0] && LOCATION_LINE.test(lines[0])) return lines.find((line) => ERROR_LINE.test(line)) ?? lines[0];
  return lines[0] ?? value.trim();
}

function reasonOf(text) {
  return firstLine(text).replace(/^(?:[A-Za-z_$][\w$]*)?Error(?:\s+\[[^\]]+\])?: /, "");
}

function problem(code, params = {}) {
  return { code, level: DIAGNOSIS[code]?.level ?? "error", ...params };
}

function fiberOf(entry) {
  return entry?.innerFiber ?? entry?.outerFiber ?? null;
}

function entriesOf(ctx) {
  const map = new Map();
  for (const entry of ctx.loader?.entries() ?? []) {
    if (INTERNAL.has(entry.options.name) || typeof entry.options.id !== "string") continue;
    map.set(entry.options.id, entry);
  }
  return map;
}

function declaredProviders(entries) {
  const map = new Map();
  for (const [id, entry] of entries) {
    const meta = entry.options[SOURCE];
    for (const service of new Set([...(meta?.declared?.provides ?? []), ...(meta?.provides ?? [])])) {
      if (!map.has(service)) map.set(service, []);
      map.get(service).push(id);
    }
  }
  return map;
}

function injectOf(entry) {
  const fiber = fiberOf(entry);
  if (fiber?.inject) return Object.entries(fiber.inject).map(([service, meta]) => ({ service, required: meta?.required !== false }));
  const inject = entry?.options?.[SOURCE]?.inject;
  if (!inject || typeof inject !== "object") return [];
  return [...(inject.required ?? []).map((service) => ({ service, required: true })), ...(inject.optional ?? []).map((service) => ({ service, required: false }))];
}

function ownerId(ctx) {
  const entry = entryOf(ctx);
  return entry && !INTERNAL.has(entry.options.name) && typeof entry.options.id === "string" ? entry.options.id : HOST_PROVIDER;
}

function liveProvider(ctx, service) {
  const impl = ctx.reflect._getImpl(service, false);
  if (!impl) return null;
  const providedOwner = typeof impl.value?.owner === "string" ? impl.value.owner : null;
  return { id: providedOwner ?? ownerId(impl.ctx), ready: impl.ctx.fiber?.state === ACTIVE };
}

function bestCandidate(ids, statuses) {
  const rank = (id) => RANK[statuses.get(id)?.state] ?? 4;
  return [...ids].sort((a, b) => rank(a) - rank(b))[0] ?? null;
}

function resolveUses(ctx, id, entry, status, declared, statuses) {
  const waitingSet = status.state === "waiting" ? new Set(status.waitingFor ?? []) : null;
  const scope = fiberOf(entry)?.ctx ?? ctx;
  const base = injectOf(entry);
  const seen = new Set(base.map((item) => item.service));
  const list = waitingSet
    ? [...base, ...[...waitingSet].filter((service) => !seen.has(service)).map((service) => ({ service, required: true }))]
    : base;
  return list.map(({ service, required }) => {
    const live = liveProvider(scope, service);
    if (live?.ready && !waitingSet?.has(service)) return { service, required, provider: live.id, ready: true };
    const candidates = (declared.get(service) ?? []).filter((other) => other !== id);
    const provider = live && live.id !== HOST_PROVIDER ? live.id : bestCandidate(candidates, statuses);
    return { service, required, provider: provider ?? (live ? HOST_PROVIDER : null), ready: false };
  });
}

function requiresOf(entry, status) {
  const requires = entry?.options?.[SOURCE]?.requires ?? {};
  const missing = status.blocked?.by === "requires" ? status.blocked.missing : [];
  return Object.entries(requires).map(([plugin, range]) => ({ plugin, range, required: true, ready: !missing.some((item) => item.id === plugin) }));
}

function enhancesOf(entry, status) {
  if (Array.isArray(status.enhances) && status.enhances.length > 0) {
    return status.enhances.map((item) => ({ plugin: item.id, range: item.range, required: false, ready: Boolean(item.active) }));
  }
  const enhances = entry?.options?.[SOURCE]?.enhances ?? {};
  return Object.entries(enhances).map(([plugin, range]) => ({ plugin, range, required: false, ready: false }));
}

function waitingProblem(use, status, ctx, statuses, appVersion) {
  const { service, provider } = use;
  const tier = status.tier ?? null;
  if (tier === "restricted" && RESTRICTED_BLOCKED_SERVICE_SET.has(service)) {
    return problem("service-restricted", { service });
  }
  if (tier && liveProvider(ctx, service)?.ready) {
    return problem("service-out-of-reach", { service });
  }
  if (!provider || provider === HOST_PROVIDER) {
    const scope = /^([a-z][a-z0-9-]*)\./.exec(service)?.[1];
    return scope ? problem("service-missing", { service, scope }) : problem("app-service-missing", { service, current: appVersion ?? "?" });
  }
  const other = statuses.get(provider);
  const state = other?.state ?? "unknown";
  if (state === "disabled") return problem("service-provider-off", { service, provider });
  if (state === "failed" || state === "auto-disabled") return problem("service-provider-failed", { service, provider, reason: reasonOf(other.lastError?.text ?? other.error ?? other.reason ?? state) });
  if (state === "waiting") return problem("service-provider-waiting", { service, provider });
  if (state === "running") return problem("service-not-provided", { service, provider });
  return problem("service-provider-not-running", { service, provider, state });
}

function requiredProblem({ id, range, found, off }) {
  if (off) return problem("required-plugin-off", { plugin: id, range });
  if (found) return problem("required-plugin-version", { plugin: id, range, found });
  return problem("required-plugin-missing", { plugin: id, range });
}

function manifestProblems(status, entry, appVersion) {
  const rejected = entry?.options?.[SOURCE]?.rejected;
  const reason = rejected?.reason ?? status.reason ?? "";
  if (rejected?.missing) return [problem("package-missing", { reason })];
  const errors = rejected?.errors ?? (status.blocked?.by === "manifest" ? status.blocked.errors : []) ?? [];
  const engine = errors.find((issue) => issue?.code === "engine");
  if (engine) {
    const range = /^needs \S+ (.+), this is \S+$/.exec(engine.message ?? "")?.[1] ?? "?";
    return [problem("engine-mismatch", { range, current: appVersion ?? "?" })];
  }
  if (errors.length > 0) return [problem("manifest-invalid", { errors: errors.map((issue) => issue.message ?? String(issue)) })];
  return [problem("load-rejected", { reason })];
}

function validationText(error) {
  return error.issues.map((issue) => (issue?.path?.length ? `${issue.message} (${issue.path.map((part) => part?.key ?? part).join(".")})` : issue?.message)).join("; ");
}

export function classifyFailure(error, text, ctx = null) {
  const reason = firstLine(error?.message ?? text);
  const data = error?.data ?? {};
  if (error?.code === "experimental-required") return problem("experimental-undeclared", { service: data.service ?? "?" });
  if (error?.code === "service-scope" || error?.code === "reserved") return problem("service-name-not-allowed", { service: data.service ?? "?", error: reason });
  if (error?.code === "restricted") return problem("permission-restricted", { capability: data.capability ?? "?" });
  if (error?.code === "ERR_ACCESS_DENIED" || error?.code === "forbidden" || /ERR_ACCESS_DENIED/.test(text)) return problem("permission-denied", { error: reason });
  if (Array.isArray(error?.issues)) return problem("config-invalid", { error: validationText(error) });
  const experimental = /(\S+) is experimental; add "\1" to fuyu\.experimental/.exec(text);
  if (experimental) return problem("experimental-undeclared", { service: experimental[1] });
  const restricted = /cannot use ctx\.(\w+); install it from the market/.exec(text);
  if (restricted) return problem("permission-restricted", { capability: restricted[1] });
  const conflict = /service "([^"]+)" has been registered/.exec(text);
  if (conflict) {
    const impl = ctx?.reflect._getImpl(conflict[1], false);
    const providedOwner = typeof impl?.value?.owner === "string" ? impl.value.owner : null;
    return problem("service-conflict", { service: conflict[1], provider: providedOwner ?? (impl ? ownerId(impl.ctx) : "?") });
  }
  return problem("start-failed", { error: reason, detail: text.slice(0, DETAIL_LIMIT) });
}

function failureProblems(status, entry, ctx) {
  if (status.blocked?.by === "manifest") return null;
  if (status.blocked?.by === "tier" && (!status.blocked?.tier || status.blocked?.tier === "restricted")) {
    const text = String(status.error ?? status.reason ?? "the restricted plugin host did not start");
    return [problem("restricted-host-failed", { error: firstLine(text), detail: text.slice(0, DETAIL_LIMIT) })];
  }
  const imported = entry?.[IMPORT_ERROR];
  const fiber = fiberOf(entry);
  const remote = Boolean(entry?.options?.[TIER]);
  if (imported || (!fiber && entry && !remote)) {
    const text = String(imported?.stack ?? imported ?? status.error ?? "the plugin did not load");
    return [problem("import-failed", { error: firstLine(imported?.message ?? text), detail: text.slice(0, DETAIL_LIMIT) })];
  }
  const error = fiber?._error;
  const text = String(error?.stack ?? error ?? status.error ?? status.reason ?? "");
  return [classifyFailure(error, text, ctx)];
}

function stateProblems(status, entry, uses, context) {
  const { ctx, statuses, appVersion } = context;
  switch (status.state) {
    case "disabled":
      return [problem("turned-off")];
    case "dormant":
      return [problem("dormant", { conditions: status.blocked?.conditions ?? [] })];
    case "safe-mode":
      return [problem("safe-mode", { mode: status.blocked?.mode ?? "?" })];
    case "bisect":
      return [problem("bisect-off")];
    case "auto-disabled":
      if (status.blocked?.by === "hang") {
        return [problem("paused-hang", { seconds: Math.max(1, Math.round((status.blocked?.hangMs ?? 4500) / 1000)), reason: reasonOf(status.lastError?.text ?? status.reason) })];
      }
      if (status.blocked?.by === "oom") {
        return [problem("paused-oom", { quotaMb: status.blocked?.quotaMb ?? 48, reason: reasonOf(status.lastError?.text ?? status.reason) })];
      }
      return [problem("paused-errors", { errors: status.blocked?.errors ?? 0, seconds: Math.round((status.blocked?.windowMs ?? 0) / 1000), reason: reasonOf(status.lastError?.text ?? status.reason) })];
    case "waiting": {
      if (status.blocked?.by === "requires") return status.blocked.missing.map(requiredProblem);
      const waitingFor = status.waitingFor ?? [];
      const matched =
        waitingFor.length > 0
          ? uses.filter((use) => use.required && !use.ready && waitingFor.includes(use.service))
          : uses.filter((use) => use.required && !use.ready);
      return matched.map((use) => waitingProblem(use, status, ctx, statuses, appVersion));
    }
    case "failed":
      return failureProblems(status, entry, ctx) ?? manifestProblems(status, entry, appVersion);
    default:
      return [];
  }
}

function warnings(status, uses, ignored) {
  const found = [];
  const undeclared = status.undeclared ?? {};
  if (undeclared.network?.length) found.push(problem("network-undeclared", { hosts: undeclared.network }));
  const names = [...(undeclared.provides ?? []), ...(undeclared.client ?? []), ...(undeclared.commands ?? [])];
  if (names.length) found.push(problem("manifest-undeclared", { names }));
  if (ignored?.length) found.push(problem("config-ignored", { keys: ignored }));
  if (status.state === "running") {
    for (const service of status.waitingFor ?? []) found.push(problem("seam-out-of-reach", { service }));
    for (const use of uses) if (!use.required && !use.ready && use.provider !== HOST_PROVIDER) found.push(problem("optional-service-missing", { service: use.service }));
  }
  return found;
}

function devEngineProblems(entry, appVersion) {
  const meta = entry?.options?.[SOURCE];
  if (meta?.source !== "dev" || typeof meta.engines !== "string" || typeof appVersion !== "string" || !isValidRange(meta.engines)) return [];
  return satisfies(appVersion, meta.engines, { includePrerelease: true }) ? [] : [problem("dev-engine-mismatch", { range: meta.engines, current: appVersion })];
}

export function diagnose(ctx, statusList, { appVersion = null, ignoredConfig = null } = {}) {
  const entries = entriesOf(ctx);
  const plugins = statusList.filter((status) => typeof status?.id === "string" && entries.has(status.id));
  const statuses = new Map(plugins.map((status) => [status.id, status]));
  const declared = declaredProviders(entries);
  const graph = plugins.map((status) => {
    const entry = entries.get(status.id);
    return {
      status,
      entry,
      uses: resolveUses(ctx, status.id, entry, status, declared, statuses),
      requires: requiresOf(entry, status),
      enhances: enhancesOf(entry, status),
    };
  });
  const context = { ctx, statuses, appVersion };
  return graph.map(({ status, entry, uses, requires, enhances }) => {
    const usedBy = [
      ...graph.flatMap((other) => other.uses.filter((use) => use.provider === status.id).map((use) => ({ plugin: other.status.id, service: use.service, required: use.required }))),
      ...graph.flatMap((other) => other.requires.filter((item) => item.plugin === status.id).map((item) => ({ plugin: other.status.id, range: item.range, required: true }))),
      ...graph.flatMap((other) => other.enhances.filter((item) => item.plugin === status.id).map((item) => ({ plugin: other.status.id, range: item.range, required: false }))),
    ];
    const problems = [...stateProblems(status, entry, uses, context), ...warnings(status, uses, ignoredConfig?.(status.id) ?? []), ...devEngineProblems(entry, appVersion)];
    const result = { id: status.id, state: status.state, problems, uses: [...uses, ...requires, ...enhances], usedBy };
    for (const key of ["kind", "source", "displayName"]) if (status[key] !== undefined) result[key] = status[key];
    const version = entry?.options?.[SOURCE]?.version;
    if (typeof version === "string") result.version = version;
    return result;
  });
}
