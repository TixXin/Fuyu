import { gameModeQuiet, ruleInForce, type GameModeApp } from "../../lib/settings/gameModeApps.ts";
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

export function gameModeTuck(
  fullscreen: FullscreenState,
  settings: GameModeSettings,
  app: ForegroundAppState | null = null,
): boolean {
  const rule = settings.appAutoTuck === false ? null : ruleInForce(settings.gameModeApps ?? [], app, fullscreen);
  return (fullscreen.active && fullscreen.onIslandMonitor && settings.gameAutoTuck)
    || (rule !== null && rule.action !== "quiet" && app !== null && app.onIslandMonitor);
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
  const quietHere = gameModeQuiet(fullscreen.active && fullscreen.onIslandMonitor, settings, app?.onIslandMonitor ? rule : null);
  const gameTuck = gameModeTuck(fullscreen, settings, app);
  const windowTuck = !context.onTaskbar
    && !context.previewActive
    && !fullscreen.active
    && app !== null
    && app.onIslandMonitor
    && ((settings.maximizedAutoTuck === true && app.maximized === true)
      || (settings.browserAutoTuck === true && app.isBrowser === true));
  return { quiet, tuck: gameTuck || windowTuck, passthrough: quietHere || gameTuck };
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
