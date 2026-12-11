import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

const idsOf = (value: unknown): string[] => (Array.isArray(value) ? value.filter((id): id is string => typeof id === "string") : []);

export const PLUGIN_LINK_APPROVALS_CHANGED_EVENT = "plugin-link-approvals-changed";

export function getPluginLinkApprovals(): Promise<string[]> {
  return invoke<unknown>("get_plugin_link_approvals").then(idsOf);
}

export function revokePluginLinkApproval(pluginId: string): Promise<string[]> {
  return invoke<unknown>("revoke_plugin_link_approval", { pluginId }).then(idsOf);
}

export function listenPluginLinkApprovalsChanged(handler: (ids: string[]) => void): Promise<UnlistenFn> {
  return listen<unknown>(PLUGIN_LINK_APPROVALS_CHANGED_EVENT, ({ payload }) => handler(idsOf(payload)));
}
