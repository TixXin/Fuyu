import { setPluginPointerGrant, setPluginSystemGrant } from "../../features/plugin-kernel/api";
import { setPluginSelectionGrant } from "../../features/plugin-kernel/selection/api";
import { grantableHere, type GrantNeed } from "./pluginGrantNeeds";
import { restartPlugin } from "./pluginMarketActions";
import { grantApprovalLevel } from "./usePluginGrants";

function grant(pluginId: string, need: GrantNeed): Promise<unknown> {
  switch (need.kind) {
    case "system":
      return setPluginSystemGrant(pluginId, need.scope, true);
    case "pointer":
      return setPluginPointerGrant(pluginId, need.scope, true);
    case "selection":
      return setPluginSelectionGrant(pluginId, true);
    case "approvals":
      return need.level ? grantApprovalLevel(pluginId, need.level) : Promise.resolve();
  }
}

export async function allowPluginNeeds(pluginId: string, needs: readonly GrantNeed[], restart: boolean): Promise<void> {
  for (const need of needs.filter(grantableHere)) await grant(pluginId, need);
  if (restart) await restartPlugin(pluginId);
}
