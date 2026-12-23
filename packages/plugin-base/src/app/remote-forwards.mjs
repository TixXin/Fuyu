import { serviceError } from "../host/services.mjs";
import { SOURCE } from "../host/sources-key.mjs";
import { isVerifiedOfficialOption } from "../host/tiers.mjs";
import { displayNameFrom } from "./activities.mjs";

export function connectRemoteForwards({ extensionMap, remoteFor, remotePlugins, entryOfId, unloading, locale }) {
  const deliver = (plugin, method, params, timeoutMs) => remoteFor("rpc.deliver", plugin, { method, params }, { timeoutMs });
  const remote = Object.freeze({
    plugins: remotePlugins,
    ask: async (plugin, method, params, timeoutMs) => {
      const answer = deliver(plugin, method, params, timeoutMs);
      if (!answer) throw serviceError("not-ready", `${plugin} is not running`, { plugin });
      return answer;
    },
    official: (plugin) => isVerifiedOfficialOption(entryOfId(plugin)?.options ?? null),
    nameOf: (plugin) => displayNameFrom(entryOfId(plugin)?.options?.[SOURCE]?.displayName, String(locale()).startsWith("zh")),
    using: (plugin) => unloading.using(plugin),
  });
  if (extensionMap.pluginMcpTools) extensionMap.pluginMcpTools.remote = remote;
  if (extensionMap.pluginUris) extensionMap.pluginUris.remote = remote;
  if (extensionMap.pluginActivities) extensionMap.pluginActivities.forward = (plugin, params) => deliver(plugin, "activityPressed", params) ?? false;
}
