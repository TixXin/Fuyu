import type { MarketCapabilitySet, MarketCatalogPlugin, MarketLocalizedText, MarketRevocation, MarketVersionCandidate } from "@fuyu/plugin-services";
import type { BuiltinPluginName } from "../../i18n/sections/settings/pluginHost";
import { BUILTIN_PROVIDES, stateOf } from "./pluginServiceStatus.ts";
import type { PluginStatus, RequiredPlugin } from "./usePluginHostStatus";

export type RowDot = "ok" | "off" | "bad" | "wait";

export type RowLabel = "off" | "failed" | "paused" | "waiting" | "safe" | "unknown" | "bisect" | "starting" | "stopped" | "waitingRuntime" | "dormant";

export type RowNote =
  | { kind: "failed"; text: string }
  | { kind: "paused"; errors: number; seconds: number }
  | { kind: "waiting"; service: string; provider: BuiltinPluginName | null; providerState: ProviderState }
  | { kind: "requires"; missing: NamedRequirement[] }
  | { kind: "unreachable"; windows: string[] }
  | { kind: "interfaceHeld" }
  | { kind: "revoked"; reasons: MarketLocalizedText[]; fixVersion?: string }
  | { kind: "warned"; reasons: MarketLocalizedText[]; update: string | null }
  | { kind: "held"; version: string; added: MarketCapabilitySet }
  | { kind: "trust"; version: string }
  | { kind: "grant"; count: number }
  | { kind: "update"; version: string; fresh: boolean };

export type ProviderState = "off" | "down" | "starting" | "unreachable";

export type NamedRequirement = RequiredPlugin & { title?: string; listed?: boolean };

export interface RowStatus {
  dot: RowDot;
  label: RowLabel | null;
  note: RowNote | null;
  extra?: RowNote;
  attention: boolean;
}

export interface RowContext {
  live: boolean;
  runtime: "ready" | "downloading" | "failed";
  builtins?: readonly { id: string; enabled: boolean }[] | null;
  hosted?: readonly PluginStatus[] | null;
  missingGrants?: ReadonlyMap<string, number> | null;
  nameRequired?: (id: string) => { title: string; listed: boolean };
}

const DOWN_STATES = new Set(["failed", "auto-disabled", "safe-mode", "bisect", "stopped", "unloading"]);

const ATTENTION_NOTES = new Set<RowNote["kind"]>(["failed", "paused", "waiting", "requires", "unreachable", "revoked", "warned", "trust", "held", "grant"]);

export function marketActionCandidate(plugin: MarketCatalogPlugin): { candidate: MarketVersionCandidate; isUpdate: boolean } | null {
  if (!plugin.installedVersion) {
    const candidate = plugin.install ?? plugin.manual;
    return candidate ? { candidate, isUpdate: false } : null;
  }
  const candidate = plugin.autoUpdate ?? plugin.manual;
  return candidate ? { candidate, isUpdate: true } : null;
}

const ERROR_LINE = /^(?:[A-Za-z_$][\w$]*)?Error(?:\s+\[[^\]]+\])?:\s*\S/;

const LOCATION_LINE = /^(?:file:\/\/\S*|\/\S*|[A-Za-z]:[\\/]\S*?)(?:\?\S*)?:\d+(?::\d+)?$/;

export function firstLine(text: string): string {
  const lines = text.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
  if (lines[0] && LOCATION_LINE.test(lines[0])) return lines.find((line) => ERROR_LINE.test(line)) ?? lines[0];
  return lines[0] ?? text.trim();
}

function waitingNote(plugin: PluginStatus, context: RowContext): RowNote | null {
  const service = plugin.waitingFor?.[0];
  if (!service) return null;
  const provider = (Object.entries(BUILTIN_PROVIDES).find(([, services]) => services?.includes(service))?.[0] ?? null) as BuiltinPluginName | null;
  const hosted = provider ? context.hosted?.find((item) => item.id === provider) : undefined;
  const state = hosted ? stateOf(hosted) : null;
  const providerState: ProviderState =
    provider !== null && (state === "disabled" || context.builtins?.find((item) => item.id === provider)?.enabled === false)
      ? "off"
      : state && DOWN_STATES.has(state)
        ? "down"
        : state === "running" && Boolean(plugin.tier)
          ? "unreachable"
          : "starting";
  return { kind: "waiting", service, provider, providerState };
}

function requiresNote(missing: readonly RequiredPlugin[], context: RowContext): RowNote {
  const { nameRequired } = context;
  return { kind: "requires", missing: missing.map((item) => (nameRequired ? { ...item, ...nameRequired(item.id) } : item)) };
}

function updateCandidate(market: MarketCatalogPlugin): MarketVersionCandidate | null {
  const action = marketActionCandidate(market);
  return action?.isUpdate && action.candidate.version !== market.installedVersion ? action.candidate : null;
}

function marketNote(market: MarketCatalogPlugin | undefined, revocation: MarketRevocation | null): RowNote | null {
  const candidate = market?.installedVersion ? updateCandidate(market) : null;
  if (revocation?.level === "disable" || (!revocation && market?.installedVersion && market.revoked)) {
    const fixVersion = candidate && (candidate.trustChange || candidate.confirmation.trustChange || market?.autoUpdateHeld) ? candidate.version : undefined;
    return { kind: "revoked", reasons: revocation?.reasons ?? [], ...(fixVersion ? { fixVersion } : {}) };
  }
  if (revocation?.level === "warn") return { kind: "warned", reasons: revocation.reasons, update: candidate?.version ?? null };
  if (!market || !candidate) return null;
  if (candidate.trustChange || candidate.confirmation.trustChange) return { kind: "trust", version: candidate.version };
  if (market.autoUpdateHeld) return { kind: "held", version: market.autoUpdateHeld.version, added: market.autoUpdateHeld.newCapabilities };
  return { kind: "update", version: candidate.version, fresh: Boolean(candidate.fresh) };
}

function hostPart(plugin: PluginStatus, context: RowContext): Pick<RowStatus, "dot" | "label" | "note"> {
  const state = stateOf(plugin);
  if (state === "disabled") return { dot: "off", label: "off", note: null };
  if (!context.live) return { dot: "off", label: "unknown", note: null };
  if (context.runtime !== "ready" && state !== "running") return { dot: "wait", label: "waitingRuntime", note: null };
  switch (state) {
    case "failed":
      return { dot: "bad", label: "failed", note: { kind: "failed", text: firstLine(plugin.lastError?.text ?? plugin.error ?? plugin.reason ?? "") } };
    case "auto-disabled": {
      const blocked = plugin.blocked?.by === "errors" ? plugin.blocked : null;
      return { dot: "bad", label: "paused", note: { kind: "paused", errors: blocked?.errors ?? 0, seconds: Math.round((blocked?.windowMs ?? 0) / 1000) } };
    }
    case "safe-mode":
      return { dot: "off", label: "safe", note: null };
    case "bisect":
      return { dot: "off", label: "bisect", note: null };
    case "waiting":
      return { dot: "wait", label: "waiting", note: plugin.blocked?.by === "requires" ? requiresNote(plugin.blocked.missing, context) : waitingNote(plugin, context) };
    case "loading":
      return { dot: "wait", label: "starting", note: null };
    case "dormant":
      return { dot: "ok", label: "dormant", note: null };
    case "stopped":
    case "unloading":
      return { dot: "off", label: "stopped", note: null };
    default:
      return plugin.unreachableClients?.length ? { dot: "bad", label: null, note: { kind: "unreachable", windows: plugin.unreachableClients } } : { dot: "ok", label: null, note: null };
  }
}

const INTERFACE_LABELS = new Set<RowLabel | null>([null, "dormant", "starting"]);

export function interfaceHeld(plugin: PluginStatus): boolean {
  return Boolean(plugin.heldClients?.length);
}

export function pluginRowStatus(plugin: PluginStatus, market: MarketCatalogPlugin | undefined, context: RowContext, revocation: MarketRevocation | null = market?.revocation ?? null): RowStatus {
  const host = hostPart(plugin, context);
  const missing = context.missingGrants?.get(plugin.id) ?? 0;
  const fromMarket = marketNote(market, revocation);
  const grantNote: RowNote | null = missing > 0 && fromMarket?.kind !== "revoked" && host.label !== "off" && (host.note === null || host.note.kind === "failed") ? { kind: "grant", count: missing } : null;
  const heldNote: RowNote | null = interfaceHeld(plugin) && INTERFACE_LABELS.has(host.label) ? { kind: "interfaceHeld" } : null;
  const note = grantNote ?? host.note ?? heldNote ?? fromMarket;
  const extra = note === fromMarket ? null : fromMarket;
  const attention = host.dot === "bad" || host.label === "waiting" || [note, extra].some((item) => item !== null && ATTENTION_NOTES.has(item.kind));
  return { ...host, note, ...(extra ? { extra } : {}), attention };
}

export function rowNotes(status: Pick<RowStatus, "note" | "extra">): RowNote[] {
  const notes = [status.note, status.extra].filter((item): item is RowNote => Boolean(item));
  const warning = (item: RowNote) => Number(item.kind === "revoked" || item.kind === "warned");
  return notes.sort((a, b) => warning(b) - warning(a));
}

export function noteOfKind<K extends RowNote["kind"]>(status: Pick<RowStatus, "note" | "extra">, kind: K): Extract<RowNote, { kind: K }> | null {
  return (rowNotes(status).find((item) => item.kind === kind) as Extract<RowNote, { kind: K }> | undefined) ?? null;
}
