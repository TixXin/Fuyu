import { useEffect } from "react";
import { isMacOS } from "../../../lib/platform";
import { defineSlot } from "../../plugin-kernel/slots";
import { useBuiltinConfig } from "../../plugin-kernel/useBuiltinPlugins";
import { useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { setHideNativeOsd } from "../api";
import { readSystemLevelsConfig, shouldHideNativeOsd } from "../systemLevelsConfig.ts";
import { useLevelPopup } from "../useLevelPopup";
import { levelState } from "./islandState";
import { OWNER } from "./owner.ts";

type RunnerProps = {
  mode: string;
  isTucked: boolean;
  quiet: boolean;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");

function LevelAlerts({ mode, isTucked, quiet }: RunnerProps) {
  const change = useLevelPopup(!quiet && mode === "collapsed" && !isTucked);
  const config = readSystemLevelsConfig(useBuiltinConfig(OWNER));
  const hideNativeOsd = shouldHideNativeOsd(config, { isMacOS, quiet, pluginEnabled: true });

  useEffect(() => {
    if (isMacOS) return;
    void setHideNativeOsd(hideNativeOsd).catch((error: unknown) =>
      console.error("Failed to sync native OSD suppression state", error),
    );
    return () => {
      if (hideNativeOsd) {
        void setHideNativeOsd(false).catch((error: unknown) =>
          console.error("Failed to restore native OSD on unload", error),
        );
      }
    };
  }, [hideNativeOsd]);

  levelState.useProvide(change);
  useIslandContributions(OWNER, "system-levels.alert", change ? [{ kind: "alert", item: "level" }] : []);
  return null;
}

runnerSlot.add({ id: "system-levels.alert", component: LevelAlerts }, OWNER);
