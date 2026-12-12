import { useState } from "react";
import { grantNeeds } from "./pluginGrantNeeds";
import { PluginGrantPrompt } from "./PluginGrantPrompt";
import { stateOf } from "./pluginServiceStatus.ts";
import { usePluginGrants } from "./usePluginGrants";
import type { PluginStatus } from "./usePluginHostStatus";

export function PluginInstallGrantPrompt({ plugin, title, onOpenDetails }: { plugin: PluginStatus | undefined; title: string; onOpenDetails: () => void }) {
  const grantsOf = usePluginGrants(plugin !== undefined);
  const [closed, setClosed] = useState(false);
  if (!plugin || !grantsOf || closed) return null;
  const needs = grantNeeds(plugin.permissions, grantsOf(plugin.id));
  if (needs.length === 0) return null;
  return (
    <PluginGrantPrompt
      pluginId={plugin.id}
      title={title}
      needs={needs}
      restart={stateOf(plugin) === "failed"}
      onClose={() => setClosed(true)}
      onOpenDetails={() => {
        setClosed(true);
        onOpenDetails();
      }}
    />
  );
}
