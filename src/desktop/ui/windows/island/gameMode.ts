import { findGameModeApp, gameModeQuiet, type GameModeApp } from "../../lib/settings/gameModeApps.ts";
import type { IslandMode } from "./types.ts";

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

export function gameModeTuck(
  fullscreen: FullscreenState,
  settings: GameModeSettings,
  app: ForegroundAppState | null = null,
): boolean {
  const listed = app ? findGameModeApp(settings.gameModeApps ?? [], app.process) : null;
  return (fullscreen.active && fullscreen.onIslandMonitor && settings.gameAutoTuck)
    || (listed !== null && listed.action !== "quiet" && app !== null && app.onIslandMonitor);
}

export function effectiveGameTuckStyle<T extends string>(tuckStyle: T, hideTuckStrip: boolean): T | "hidden" {
  return hideTuckStrip ? "hidden" : tuckStyle;
}

export function gameModeEffects(
  fullscreen: FullscreenState,
  settings: GameModeSettings,
  app: ForegroundAppState | null = null,
  context: GameModeContext = {},
): GameModeEffects {
  const quiet = gameModeQuiet(fullscreen.active, settings, app?.process);
  const gameTuck = gameModeTuck(fullscreen, settings, app);
  const windowTuck = !context.onTaskbar
    && !context.previewActive
    && !fullscreen.active
    && app !== null
    && app.onIslandMonitor
    && ((settings.maximizedAutoTuck === true && app.maximized === true)
      || (settings.browserAutoTuck === true && app.isBrowser === true));
  return { quiet, tuck: gameTuck || windowTuck, passthrough: quiet || gameTuck };
}

export type GameTuckState = {
  tuck: boolean;
  mode: IslandMode;
  tuckedByGame: boolean;
};

export type GameTuckInput = {
  tuck: boolean;
  mode: IslandMode;
  isTucked: boolean;
};

export type GameTuckAction = "tuck" | "reveal" | "none";

export const INITIAL_GAME_TUCK_STATE: GameTuckState = {
  tuck: false,
  mode: "collapsed",
  tuckedByGame: false,
};

export function nextGameTuckAction(
  prev: GameTuckState,
  input: GameTuckInput,
): { action: GameTuckAction; state: GameTuckState } {
  if (input.tuck) {
    const entered = !prev.tuck;
    const collapsedFromExpanded = prev.mode === "expanded" && input.mode === "collapsed";
    if (!input.isTucked && (entered || collapsedFromExpanded)) {
      return {
        action: "tuck",
        state: { tuck: true, mode: "collapsed", tuckedByGame: true },
      };
    }
    return {
      action: "none",
      state: { tuck: true, mode: input.mode, tuckedByGame: input.isTucked ? prev.tuckedByGame : false },
    };
  }
  if (prev.tuck && prev.tuckedByGame && input.isTucked) {
    return {
      action: "reveal",
      state: { tuck: false, mode: input.mode, tuckedByGame: false },
    };
  }
  return {
    action: "none",
    state: { tuck: false, mode: input.mode, tuckedByGame: false },
  };
}
