import { useEffect, useState } from "react";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { isBuiltinEnabled, subscribeBuiltinPlugins, switchBuiltinPlugin } from "../plugin-kernel/builtinSwitches";

export function AiPluginRow({ plugin, title, description }: { plugin: string; title: string; description: string }) {
  const [on, setOn] = useState(false);
  const [switching, setSwitching] = useState(false);

  useEffect(() => subscribeBuiltinPlugins((plugins) => setOn(isBuiltinEnabled(plugins, plugin, false))), [plugin]);

  const change = (next: boolean) => {
    setOn(next);
    setSwitching(true);
    switchBuiltinPlugin(plugin, next)
      .catch((error: unknown) => {
        console.error(`Could not switch ${plugin}`, error);
        setOn(!next);
      })
      .finally(() => setSwitching(false));
  };

  return <SettingsToggleRow since="off" title={title} description={description} checked={on} disabled={switching} onChange={change} />;
}
