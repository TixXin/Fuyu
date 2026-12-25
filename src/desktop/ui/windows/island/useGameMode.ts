import { useEffect, useRef, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getForegroundApp, getForegroundFullscreen, listenForegroundApp, listenForegroundFullscreen } from "./api";
import {
  effectiveGameTuckStyle,
  gameModeBlocksInput,
  gameModeEffects,
  gameModeTuck,
  INITIAL_GAME_TUCK_STATE,
  needsFullscreenState,
  nextGameTuckAction,
  tucksForListedWindow,
  type ForegroundAppState,
  type FullscreenState,
  type GameModeEffects,
  type GameModeSettings,
  type GameTuckState,
} from "./gameMode";
import { followNative } from "./followNative";
export { effectiveGameTuckStyle };
import type { IslandMode } from "./types";

const NOT_FULLSCREEN: FullscreenState = { active: false, onIslandMonitor: false };

function logError(error: unknown) {
  console.error("Failed to watch the app in front", error);
}

function useWatched<T>(watching: boolean, read: () => Promise<T>, subscribe: (handler: (value: T) => void) => Promise<UnlistenFn>, idle: T): T {
  const [value, setValue] = useState<T>(idle);
  useEffect(() => {
    if (!watching) return;
    const stop = followNative(subscribe, read, setValue, logError);
    return () => {
      stop();
      setValue(idle);
    };
  }, [idle, read, subscribe, watching]);
  return watching ? value : idle;
}

type GameModeActions = {
  mode: IslandMode;
  isTucked: boolean;
  autoTucked: boolean;
  previewActive?: boolean;
  onTaskbar?: boolean;
  collapseIsland: () => void;
  autoTuck: () => void;
  revealIsland: () => void;
};

export type GameModeView = GameModeEffects & { hideTuckStrip: boolean; blocksInput: boolean; listedWindow: boolean };

export function useGameMode(
  settings: GameModeSettings,
  { mode, isTucked, autoTucked, previewActive = false, onTaskbar = false, collapseIsland, autoTuck, revealIsland }: GameModeActions,
): GameModeView {
  const watchWindow = settings.maximizedAutoTuck === true || settings.browserAutoTuck === true;
  const fullscreen = useWatched(
    needsFullscreenState(settings),
    getForegroundFullscreen,
    listenForegroundFullscreen,
    NOT_FULLSCREEN,
  );
  const app = useWatched<ForegroundAppState | null>(
    (settings.gameModeApps?.length ?? 0) > 0 || watchWindow,
    getForegroundApp,
    listenForegroundApp,
    null,
  );
  const effects = gameModeEffects(fullscreen, settings, app, { previewActive, onTaskbar });
  const hideTuckStrip = gameModeTuck(fullscreen, settings, app);
  const [heldScreen, setHeldScreen] = useState(false);
  const listedWindow = tucksForListedWindow(fullscreen, settings, app);
  const blocksInput = gameModeBlocksInput(fullscreen, settings, app);
  const screenTaken = blocksInput && (heldScreen || effects.passthrough);
  if (screenTaken !== heldScreen) setHeldScreen(screenTaken);
  const passthrough = screenTaken || effects.passthrough;
  const modeRef = useRef(mode);
  const tuckStateRef = useRef<GameTuckState>(INITIAL_GAME_TUCK_STATE);
  useEffect(() => {
    modeRef.current = mode;
  }, [mode]);

  useEffect(() => {
    if (passthrough && modeRef.current === "expanded") collapseIsland();
  }, [collapseIsland, passthrough]);

  useEffect(() => {
    const { action, state } = nextGameTuckAction(tuckStateRef.current, {
      tuck: effects.tuck,
      mode,
      isTucked,
      autoTucked,
    });
    tuckStateRef.current = state;
    if (action === "tuck") autoTuck();
    else if (action === "reveal") revealIsland();
  }, [autoTuck, autoTucked, effects.tuck, isTucked, mode, revealIsland]);

  return { ...effects, passthrough, hideTuckStrip, blocksInput, listedWindow };
}
