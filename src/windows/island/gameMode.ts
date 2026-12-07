import { findGameModeApp, type GameModeApp } from "../../lib/settings/gameModeApps.ts";

export type GameModeSettings = {
  gameDoNotDisturb: boolean;
  gameAutoTuck: boolean;
  gameModeApps?: readonly GameModeApp[];
};

export type FullscreenState = { active: boolean; onIslandMonitor: boolean };

export type ForegroundAppState = { process: string; name: string; onIslandMonitor: boolean };

export type GameModeEffects = {
  quiet: boolean;
  tuck: boolean;
  passthrough: boolean;
};

export function gameModeEffects(fullscreen: FullscreenState, settings: GameModeSettings, app: ForegroundAppState | null = null): GameModeEffects {
  const listed = app ? findGameModeApp(settings.gameModeApps ?? [], app.process) : null;
  const quiet = (fullscreen.active && settings.gameDoNotDisturb) || (listed !== null && listed.action !== "tuck");
  const tuck = (fullscreen.active && fullscreen.onIslandMonitor && settings.gameAutoTuck)
    || (listed !== null && listed.action !== "quiet" && app !== null && app.onIslandMonitor);
  return { quiet, tuck, passthrough: quiet || tuck };
}
