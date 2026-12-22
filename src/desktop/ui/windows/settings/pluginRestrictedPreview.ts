import type { MarketPackageSignature, PluginInstallConfirmation } from "@fuyu/plugin-services";

export type RestrictedCapabilityKind =
  | "replaces"
  | "provides"
  | "permissions"
  | "windows"
  | "binaries"
  | "secrets"
  | "hostApis"
  | "nodeApis";

export interface RestrictedCapabilityItem {
  kind: RestrictedCapabilityKind;
  detail: string[];
}

const RESTRICTED_PERMISSIONS = new Set([
  "approvals:read",
  "approvals:decide",
  "approvals:submit",
  "pointer:region",
  "pointer:global",
  "system:audio",
  "system:display",
  "system:power",
  "system:apps",
  "system:radio",
  "computer:control",
  "input:simulate",
  "windows:write",
  "clipboard:rich",
  "clipboard:read",
  "capture:screen",
  "drag:files",
  "biometrics:authenticate",
  "agents:transcript",
]);

const RESTRICTED_SECRETS = new Set(["secrets/v1", "accounts/v1"]);
const RESTRICTED_WINDOW_INJECT = new Set(["windows", "tray"]);
const RESTRICTED_WINDOW_SLOTS = new Set(["plugin-window.view/v1", "tray.card/v1"]);
const RESTRICTED_HOST_APIS = new Set(["island", "settings", "activities", "mcp", "uri", "process"]);
const RESTRICTED_NODE_APIS = new Set(["child_process", "worker_threads", "cluster", "vm", "fs", "fs/promises"]);

export function willInstallRestricted(pending: {
  kind: "install" | "update" | "file";
  confirmation: Pick<PluginInstallConfirmation, "origin" | "alreadyTrusted">;
  signature?: Pick<MarketPackageSignature, "status" | "blocked">;
}): boolean {
  if (pending.confirmation.alreadyTrusted) return false;
  if (pending.kind === "file") {
    return !pending.signature?.blocked && pending.signature?.status !== "verified-market";
  }
  return Boolean(pending.confirmation.origin);
}

export function restrictedCapabilitiesOf(confirmation: Partial<PluginInstallConfirmation>): RestrictedCapabilityItem[] {
  const items: RestrictedCapabilityItem[] = [];
  const add = (kind: RestrictedCapabilityKind, list: readonly string[]) => {
    const unique = [...new Set(list.filter((entry) => typeof entry === "string" && entry.trim() !== ""))];
    if (unique.length > 0) items.push({ kind, detail: unique });
  };

  const replaces = Array.isArray(confirmation.replaces) ? confirmation.replaces : [];
  const replaceSet = new Set(replaces);
  const provides = (Array.isArray(confirmation.provides) ? confirmation.provides : []).filter((svc) => !replaceSet.has(svc));
  const permissions = (Array.isArray(confirmation.permissions) ? confirmation.permissions : []).filter((perm) => RESTRICTED_PERMISSIONS.has(perm));
  const injected = [
    ...(Array.isArray(confirmation.inject?.required) ? confirmation.inject.required : []),
    ...(Array.isArray(confirmation.inject?.optional) ? confirmation.inject.optional : []),
  ];
  const slots = Array.isArray(confirmation.slots) ? confirmation.slots : [];
  const windows = [
    ...slots.filter((slot) => RESTRICTED_WINDOW_SLOTS.has(slot)),
    ...injected.filter((name) => RESTRICTED_WINDOW_INJECT.has(name)),
  ];
  const binaries = Array.isArray(confirmation.binaries) ? confirmation.binaries : [];
  const secrets = injected.filter((name) => RESTRICTED_SECRETS.has(name));
  const hostApis = injected.filter((name) => RESTRICTED_HOST_APIS.has(name));
  const nodeApis = (Array.isArray(confirmation.nodeApis) ? confirmation.nodeApis : [])
    .map((api) => api.replace(/^node:/, ""))
    .filter((api) => RESTRICTED_NODE_APIS.has(api));

  add("replaces", replaces);
  add("provides", provides);
  add("permissions", permissions);
  add("windows", windows);
  add("binaries", binaries);
  add("secrets", secrets);
  add("hostApis", hostApis);
  add("nodeApis", nodeApis);
  return items;
}
