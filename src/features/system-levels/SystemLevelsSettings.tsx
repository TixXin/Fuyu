import { Volume2 } from "lucide-react";
import { SettingsIconTitle } from "../../components/settings/SettingsIconTitle";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import type { IslandSettings } from "../../lib/settings/types";
import { isBuiltinEnabled, setBuiltinConfig, switchBuiltinPlugin } from "../plugin-kernel/builtinSwitches";
import { useBuiltinConfig, useBuiltinPlugins } from "../plugin-kernel/useBuiltinPlugins";
import { setHideNativeOsd } from "./api";
import { OWNER } from "./plugin/owner.ts";
import { readSystemLevelsConfig } from "./systemLevelsConfig.ts";

function save(key: string, value: boolean) {
  void setBuiltinConfig(OWNER, key, value ? true : null).catch((error: unknown) =>
    console.error(`Could not save system-levels.${key}`, error),
  );
}

export function SystemLevelsSettings({ settings }: { settings: IslandSettings }) {
  const text = useTranslation().settings.levelPopup;
  const plugins = useBuiltinPlugins();
  const enabled = isBuiltinEnabled(plugins, OWNER, settings.levelPopup);
  const config = readSystemLevelsConfig(useBuiltinConfig(OWNER));

  return (
    <>
      <SettingsToggleRow
        title={<SettingsIconTitle icon={<Volume2 size={15} strokeWidth={1.9} />}>{text.title}</SettingsIconTitle>}
        description={isMacOS ? text.popupHintMac : text.popupHint}
        checked={enabled}
        onChange={(on) => {
          if (!on && !isMacOS) {
            void setHideNativeOsd(false).catch((error: unknown) =>
              console.error("Could not restore native volume/brightness OSD", error),
            );
          }
          void switchBuiltinPlugin(OWNER, on).catch((error: unknown) =>
            console.error("Could not switch the system-levels plugin", error),
          );
        }}
      />
      {enabled && !isMacOS && (
        <SettingsToggleRow
          indent
          title={text.hideNativeOsd}
          description={text.hideNativeOsdHint}
          checked={config.hideNativeOsd}
          onChange={(on) => {
            save("hideNativeOsd", on);
            void setHideNativeOsd(on).catch((error: unknown) =>
              console.error("Could not update native volume/brightness OSD suppression", error),
            );
          }}
        />
      )}
    </>
  );
}
