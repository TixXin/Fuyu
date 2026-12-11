import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type PluginSelectionGrant = {
  pluginId: string;
  updatedAt: number;
};

export type SelectionSource = "accessibility" | "clipboard";

export type SelectionAuditOutcome = "succeeded" | "empty" | "denied" | "rateLimited" | "blocked" | "failed";

export type SelectionAuditEntry = {
  at: number;
  pluginId: string;
  source: SelectionSource | null;
  app: string | null;
  outcome: SelectionAuditOutcome;
};

export const PLUGIN_SELECTION_GRANTS_CHANGED_EVENT = "selection-plugin-grants-changed";

export function getPluginSelectionGrants(): Promise<PluginSelectionGrant[]> {
  return invoke<PluginSelectionGrant[]>("get_plugin_selection_grants");
}

export function setPluginSelectionGrant(pluginId: string, granted: boolean): Promise<PluginSelectionGrant | null> {
  return invoke<PluginSelectionGrant | null>("set_plugin_selection_grant", { pluginId, granted });
}

export function revokePluginSelectionGrants(pluginId: string): Promise<boolean> {
  return invoke<boolean>("revoke_plugin_selection_grants", { pluginId });
}

export function getPluginSelectionAudit(): Promise<SelectionAuditEntry[]> {
  return invoke<SelectionAuditEntry[]>("get_plugin_selection_audit");
}

export function listenPluginSelectionGrantsChanged(handler: (grants: PluginSelectionGrant[]) => void): Promise<UnlistenFn> {
  return listen<PluginSelectionGrant[]>(PLUGIN_SELECTION_GRANTS_CHANGED_EVENT, ({ payload }) => {
    handler(Array.isArray(payload) ? payload : []);
  });
}
