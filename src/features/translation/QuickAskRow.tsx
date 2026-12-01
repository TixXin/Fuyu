import { useEffect, useState } from "react";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { isBuiltinEnabled, subscribeBuiltinPlugins, switchBuiltinPlugin } from "../plugin-kernel/builtinSwitches";

const ASK_PLUGIN = "ask";
const SHORTCUT = isMacOS ? "Option+Shift+A" : "Alt+Shift+A";

export function QuickAskRow() {
  const t = useTranslation().translator;
  const [on, setOn] = useState(false);
  const [switching, setSwitching] = useState(false);

  useEffect(() => subscribeBuiltinPlugins((plugins) => setOn(isBuiltinEnabled(plugins, ASK_PLUGIN, false))), []);

  const change = (next: boolean) => {
    setOn(next);
    setSwitching(true);
    switchBuiltinPlugin(ASK_PLUGIN, next)
      .catch((error: unknown) => {
        console.error("Could not switch quick ask", error);
        setOn(!next);
      })
      .finally(() => setSwitching(false));
  };

  return <SettingsToggleRow title={t.quickAsk} description={t.quickAskHint(SHORTCUT)} checked={on} disabled={switching} onChange={change} />;
}
