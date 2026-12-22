import type { MarketRevocation } from "@fuyu/plugin-services";
import type { PointerScope, SystemControlScope } from "../../features/plugin-kernel/api";

export const SYSTEM_SCOPES: readonly SystemControlScope[] = ["audio", "display", "power", "apps", "radio", "computer", "input", "windows-read", "windows-write", "capture-screen", "drag-files", "biometrics", "agents-transcript", "clipboard-read"];
export const POINTER_SCOPES: readonly PointerScope[] = ["region", "global"];

const SYSTEM_PERMISSIONS: Partial<Record<SystemControlScope, string>> = {
  computer: "computer:control",
  input: "input:simulate",
  "windows-read": "windows:read",
  "windows-write": "windows:write",
  "capture-screen": "capture:screen",
  "drag-files": "drag:files",
  biometrics: "biometrics:authenticate",
  "agents-transcript": "agents:transcript",
  "clipboard-read": "clipboard:read",
};

export const systemScopePermission = (scope: SystemControlScope): string => SYSTEM_PERMISSIONS[scope] ?? `system:${scope}`;

const ALWAYS_ALLOWED: Readonly<Record<string, readonly SystemControlScope[]>> = { "@fuyu/mobile-bridge": ["agents-transcript", "clipboard-read"] };

export const MOBILE_BRIDGE_ID = "@fuyu/mobile-bridge";
const MOBILE_BRIDGE_SOURCES: ReadonlySet<string> = new Set(["market", "dev", "builtin"]);
export const MOBILE_BRIDGE_APPROVAL_LEVEL = "allow-session-and-deny";

export const isPhoneRemote = (pluginId?: string | null, source?: string | null): boolean => pluginId === MOBILE_BRIDGE_ID && source != null && MOBILE_BRIDGE_SOURCES.has(source);

export function systemScopesFor(pluginId?: string | null): readonly SystemControlScope[] {
  const skip = (pluginId && ALWAYS_ALLOWED[pluginId]) || [];
  return SYSTEM_SCOPES.filter((scope) => !skip.includes(scope));
}

export type GrantNeed =
  | { kind: "system"; scope: SystemControlScope }
  | { kind: "pointer"; scope: PointerScope }
  | { kind: "selection" }
  | { kind: "approvals"; level?: typeof MOBILE_BRIDGE_APPROVAL_LEVEL };

export interface PluginGrants {
  system: readonly SystemControlScope[];
  pointer: readonly PointerScope[];
  selection: boolean;
  approvals: boolean;
  approvalsUnknown?: boolean;
}

export const NO_GRANTS: PluginGrants = { system: [], pointer: [], selection: false, approvals: false };

export function grantNeeds(
  permissions: readonly string[] | null | undefined,
  grants: PluginGrants = NO_GRANTS,
  tier?: string | null,
  pluginId?: string | null,
  source?: string | null,
): GrantNeed[] {
  if (tier === "restricted") return [];
  const declared = new Set(permissions ?? []);
  const needs: GrantNeed[] = [];
  for (const scope of systemScopesFor(pluginId)) {
    if (declared.has(systemScopePermission(scope)) && !grants.system.includes(scope)) needs.push({ kind: "system", scope });
  }
  for (const scope of POINTER_SCOPES) {
    if (declared.has(`pointer:${scope}`) && !grants.pointer.includes(scope)) needs.push({ kind: "pointer", scope });
  }
  if (declared.has("selection:read") && !grants.selection) needs.push({ kind: "selection" });
  if (declared.has("approvals:decide") && !grants.approvals && !grants.approvalsUnknown) needs.push(isPhoneRemote(pluginId, source) ? { kind: "approvals", level: MOBILE_BRIDGE_APPROVAL_LEVEL } : { kind: "approvals" });
  return needs;
}

export const grantableHere = (need: GrantNeed): boolean => need.kind !== "approvals" || need.level !== undefined;
export const hasChoosableNeed = (needs: readonly GrantNeed[]): boolean => needs.some((need) => need.kind === "approvals" && need.level !== undefined);

export function needKey(need: GrantNeed): string {
  return "scope" in need ? `${need.kind}:${need.scope}` : need.kind;
}

export interface PluginGrantRequest {
  id: string;
  title: string;
  needs: GrantNeed[];
  restart: boolean;
  warning?: MarketRevocation["reasons"];
}

export function grantRequests(
  entries: readonly { id: string; title: string; enabled: boolean; revocation?: MarketRevocation | null; plugin: { permissions?: readonly string[]; tier?: string; source?: string }; status: { label: string | null } }[],
  grantsOf: ((pluginId: string) => PluginGrants) | null,
): PluginGrantRequest[] {
  if (!grantsOf) return [];
  return entries
    .filter((entry) => entry.enabled && entry.revocation?.level !== "disable")
    .map((entry) => ({ id: entry.id, title: entry.title, needs: grantNeeds(entry.plugin.permissions, grantsOf(entry.id), entry.plugin.tier, entry.id, entry.plugin.source).filter((need) => !hasChoosableNeed([need])), restart: entry.status.label === "failed", ...(entry.revocation ? { warning: entry.revocation.reasons } : {}) }))
    .filter((request) => request.needs.some(grantableHere));
}

export function missingGrantCounts(
  plugins: readonly { id: string; permissions?: readonly string[]; tier?: string; source?: string }[] | null | undefined,
  grantsOf: ((pluginId: string) => PluginGrants) | null,
): ReadonlyMap<string, number> | null {
  if (!plugins || !grantsOf) return null;
  return new Map(plugins.map((plugin) => [plugin.id, grantNeeds(plugin.permissions, grantsOf(plugin.id), plugin.tier, plugin.id, plugin.source).length]));
}
