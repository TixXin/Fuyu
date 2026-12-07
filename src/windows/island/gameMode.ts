import { findGameModeApp, type GameModeApp } from "../../lib/settings/gameModeApps.ts";

export type GameModeSettings = {
  gameDoNotDisturb: boolean;
  gameAutoTuck: boolean;
  maximizedAutoTuck?: boolean;
  browserAutoTuck?: boolean;
  gameModeApps?: readonly GameModeApp[];
};

export type FullscreenState = { active: boolean; onIslandMonitor: boolean };

export type ForegroundAppState = {
  process: string;
  name: string;
  onIslandMonitor: boolean;
  maximized?: boolean;
  isBrowser?: boolean;
};

export type GameModeContext = {
  previewActive?: boolean;
  onTaskbar?: boolean;
};

export type GameModeEffects = {
  quiet: boolean;
  tuck: boolean;
  passthrough: boolean;
};

export function gameModeEffects(
  fullscreen: FullscreenState,
  settings: GameModeSettings,
  app: ForegroundAppState | null = null,
  context: GameModeContext = {},
): GameModeEffects {
  const listed = app ? findGameModeApp(settings.gameModeApps ?? [], app.process) : null;
  const quiet = (fullscreen.active && settings.gameDoNotDisturb) || (listed !== null && listed.action !== "tuck");
  const gameTuck = (fullscreen.active && fullscreen.onIslandMonitor && settings.gameAutoTuck)
    || (listed !== null && listed.action !== "quiet" && app !== null && app.onIslandMonitor);
  const windowTuck = !context.onTaskbar
    && !context.previewActive
    && !fullscreen.active
    && app !== null
    && app.onIslandMonitor
    && ((settings.maximizedAutoTuck === true && app.maximized === true)
      || (settings.browserAutoTuck === true && app.isBrowser === true));
  return { quiet, tuck: gameTuck || windowTuck, passthrough: quiet || gameTuck };
}
