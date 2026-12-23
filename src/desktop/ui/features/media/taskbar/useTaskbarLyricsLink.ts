import { useCallback, useEffect, useRef } from "react";
import { isTauri } from "@tauri-apps/api/core";
import type { IslandSettings } from "../../../lib/settings/types";
import { listenTaskbarLyricsOpen, sendTaskbarLyricsAlign } from "./api";

export function useTaskbarLyricsLink(settings: IslandSettings, openMusic: (() => void) | null, alignPosition: (positionMs: number) => void) {
  const wanted = settings.musicEnabled && settings.lyricsTaskbar && isTauri();
  const latest = useRef(openMusic);
  latest.current = openMusic;
  const listens = openMusic !== null;

  useEffect(() => {
    if (!wanted || !listens) return;
    let didCancel = false;
    let unlisten: (() => void) | null = null;
    void listenTaskbarLyricsOpen(() => latest.current?.())
      .then((nextUnlisten) => {
        if (didCancel) nextUnlisten();
        else unlisten = nextUnlisten;
      })
      .catch((error) => console.error("Failed to listen for the taskbar lyrics", error));
    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, [wanted, listens]);

  return useCallback(
    (positionMs: number) => {
      alignPosition(positionMs);
      if (wanted) void sendTaskbarLyricsAlign(positionMs).catch(() => undefined);
    },
    [alignPosition, wanted],
  );
}
