import { fillsItsScreen, gameModeQuiet, ruleInForce, type GameModeApp } from "../../lib/settings/gameModeApps.ts";
import type { IslandMode } from "./types.ts";

export type GameModeSettings = {
  gameDoNotDisturb: boolean;
  gameAutoTuck: boolean;
  maximizedAutoTuck?: boolean;
  browserAutoTuck?: boolean;
  appAutoTuck?: boolean;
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

function listedAppTuck(fullscreen: FullscreenState, settings: GameModeSettings, app: ForegroundAppState | null): "filled" | "windowed" | null {
  if (settings.appAutoTuck === false || !app?.onIslandMonitor) return null;
  const rule = ruleInForce(settings.gameModeApps ?? [], app, fullscreen);
  if (!rule || rule.action === "quiet") return null;
  return fillsItsScreen(app, fullscreen) ? "filled" : "windowed";
}

function filledRule(fullscreen: FullscreenState, settings: GameModeSettings, app: ForegroundAppState | null): GameModeApp | null {
  return app && fillsItsScreen(app, fullscreen) ? ruleInForce(settings.gameModeApps ?? [], app, fullscreen) : null;
}

export function gameModeBlocksInput(
  fullscreen: FullscreenState,
  settings: GameModeSettings,
  app: ForegroundAppState | null = null,
): boolean {
  return gameModeQuiet(fullscreen.active, settings, filledRule(fullscreen, settings, app));
}

export function needsFullscreenState(settings: GameModeSettings): boolean {
  return settings.gameDoNotDisturb
    || settings.gameAutoTuck
    || settings.maximizedAutoTuck === true
    || settings.browserAutoTuck === true
    || (settings.gameModeApps?.length ?? 0) > 0;
}

export function gameModeTuck(
  fullscreen: FullscreenState,
  settings: GameModeSettings,
  app: ForegroundAppState | null = null,
): boolean {
  return (fullscreen.active && fullscreen.onIslandMonitor && settings.gameAutoTuck)
    || listedAppTuck(fullscreen, settings, app) === "filled";
}

export function tucksForListedWindow(
  fullscreen: FullscreenState,
  settings: GameModeSettings,
  app: ForegroundAppState | null = null,
): boolean {
  return listedAppTuck(fullscreen, settings, app) === "windowed";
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
  const rule = ruleInForce(settings.gameModeApps ?? [], app, fullscreen);
  const quiet = gameModeQuiet(fullscreen.active, settings, rule);
  const quietHere = gameModeQuiet(fullscreen.active && fullscreen.onIslandMonitor, settings, app?.onIslandMonitor ? filledRule(fullscreen, settings, app) : null);
  const gameTuck = gameModeTuck(fullscreen, settings, app);
  const listedWindow = tucksForListedWindow(fullscreen, settings, app);
  const windowTuck = !context.previewActive
    && !(fullscreen.active && fullscreen.onIslandMonitor)
    && app !== null
    && app.onIslandMonitor
    && (listedWindow
      || (settings.browserAutoTuck === true && app.isBrowser === true)
      || (settings.maximizedAutoTuck === true && app.maximized === true && !context.onTaskbar));
  return { quiet, tuck: gameTuck || windowTuck, passthrough: gameTuck || quietHere };
}

export type GameTuckState = {
  tuck: boolean;
  mode: IslandMode;
};

export type GameTuckInput = {
  tuck: boolean;
  mode: IslandMode;
  isTucked: boolean;
  autoTucked: boolean;
};

export type GameTuckAction = "tuck" | "reveal" | "none";

export const INITIAL_GAME_TUCK_STATE: GameTuckState = {
  tuck: false,
  mode: "collapsed",
};

export function nextGameTuckAction(
  prev: GameTuckState,
  { tuck, mode, isTucked, autoTucked }: GameTuckInput,
): { action: GameTuckAction; state: GameTuckState } {
  if (!tuck) return { action: autoTucked ? "reveal" : "none", state: { tuck, mode } };
  const entered = !prev.tuck;
  const collapsedFromExpanded = prev.mode === "expanded" && mode === "collapsed";
  if (!isTucked && !autoTucked && (entered || collapsedFromExpanded)) {
    return { action: "tuck", state: { tuck, mode: "collapsed" } };
  }
  return { action: "none", state: { tuck, mode } };
}
