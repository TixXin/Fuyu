import type { Context } from "@fuyu/plugin-base";
import { useCallback } from "react";
import { METHODS, activeScriptOf, stepFontSize, stepSpeed } from "./model.ts";
import { useTeleprompter } from "./useTeleprompter.ts";

export function usePrompterControls(ctx: Context) {
  const { state, error, invoke, invokeQuiet } = useTeleprompter(ctx);
  const { settings, playback, scripts } = state;
  const active = activeScriptOf(scripts, playback.activeId);

  const togglePlay = useCallback(
    (progress?: number) => {
      invoke(METHODS.setPlaying, { playing: !playback.playing, ...(progress !== undefined ? { progress } : {}) });
    },
    [invoke, playback.playing],
  );

  const syncProgress = useCallback(
    (progress: number, playing?: boolean) => {
      invokeQuiet(METHODS.setProgress, { progress, ...(playing !== undefined ? { playing } : {}) });
    },
    [invokeQuiet],
  );

  const reset = useCallback(() => invoke(METHODS.reset), [invoke]);

  const stepSpeedBy = useCallback(
    (direction: -1 | 1) => invoke(METHODS.setSettings, { speed: stepSpeed(settings.speed, direction) }),
    [invoke, settings.speed],
  );

  const stepFontBy = useCallback(
    (direction: -1 | 1) => invoke(METHODS.setSettings, { fontSize: stepFontSize(settings.fontSize, direction) }),
    [invoke, settings.fontSize],
  );

  return { state, error, invoke, invokeQuiet, active, togglePlay, syncProgress, reset, stepSpeedBy, stepFontBy };
}
