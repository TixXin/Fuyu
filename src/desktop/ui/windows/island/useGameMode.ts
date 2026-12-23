import { useEffect, useRef, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getForegroundApp, getForegroundFullscreen, listenForegroundApp, listenForegroundFullscreen } from "./api";
import {
  effectiveGameTuckStyle,
  gameModeEffects,
  gameModeTuck,
  INITIAL_GAME_TUCK_STATE,
  nextGameTuckAction,
  type ForegroundAppState,
  type FullscreenState,
  type GameModeEffects,
  type GameModeSettings,
  type GameTuckState,
} from "./gameMode";
import { waitsUntilFilled } from "../../lib/settings/gameModeApps.ts";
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
    let didCancel = false;
    let unlisten: (() => void) | null = null;
    void subscribe(setValue)
      .then((nextUnlisten) => {
        if (didCancel) nextUnlisten();
        else unlisten = nextUnlisten;
      })
      .catch(logError);
    void read()
      .then((next) => { if (!didCancel) setValue(next); })
      .catch(logError);
    return () => {
      didCancel = true;
      unlisten?.();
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

export type GameModeView = GameModeEffects & { hideTuckStrip: boolean };

export function useGameMode(
  settings: GameModeSettings,
  { mode, isTucked, autoTucked, previewActive = false, onTaskbar = false, collapseIsland, autoTuck, revealIsland }: GameModeActions,
): GameModeView {
  const watchWindow = settings.maximizedAutoTuck === true || settings.browserAutoTuck === true;
  const fullscreen = useWatched(
    settings.gameDoNotDisturb || settings.gameAutoTuck || watchWindow || (settings.gameModeApps ?? []).some(waitsUntilFilled),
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
  const screenTaken = effects.quiet && (heldScreen || effects.passthrough);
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

  return { ...effects, passthrough, hideTuckStrip };
}
