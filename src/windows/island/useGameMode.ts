import { useEffect, useRef, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getForegroundApp, getForegroundFullscreen, listenForegroundApp, listenForegroundFullscreen } from "./api";
import { gameModeEffects, type ForegroundAppState, type FullscreenState, type GameModeEffects, type GameModeSettings } from "./gameMode";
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
    };
  }, [read, subscribe, watching]);
  return watching ? value : idle;
}

type GameModeActions = {
  mode: IslandMode;
  isTucked: boolean;
  previewActive?: boolean;
  onTaskbar?: boolean;
  collapseIsland: () => void;
  tuckIsland: () => void;
  revealIsland: () => void;
};

export function useGameMode(
  settings: GameModeSettings,
  { mode, isTucked, previewActive = false, onTaskbar = false, collapseIsland, tuckIsland, revealIsland }: GameModeActions,
): GameModeEffects {
  const watchWindow = settings.maximizedAutoTuck === true || settings.browserAutoTuck === true;
  const fullscreen = useWatched(
    settings.gameDoNotDisturb || settings.gameAutoTuck || watchWindow,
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
  const tuckedByGameRef = useRef(false);
  const stateRef = useRef({ mode, isTucked });
  useEffect(() => {
    stateRef.current = { mode, isTucked };
    if (!isTucked) tuckedByGameRef.current = false;
  }, [isTucked, mode]);

  useEffect(() => {
    if (effects.quiet && stateRef.current.mode === "expanded") collapseIsland();
  }, [collapseIsland, effects.quiet]);

  useEffect(() => {
    if (effects.tuck) {
      if (!stateRef.current.isTucked) {
        tuckIsland();
        tuckedByGameRef.current = true;
      }
    } else if (tuckedByGameRef.current) {
      tuckedByGameRef.current = false;
      if (stateRef.current.isTucked) revealIsland();
    }
  }, [effects.tuck, revealIsland, tuckIsland]);

  return effects;
}
