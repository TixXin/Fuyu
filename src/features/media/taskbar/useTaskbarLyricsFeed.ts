import { useEffect, useMemo, useRef } from "react";
import { isTauri } from "@tauri-apps/api/core";
import type { IslandSettings } from "../../../lib/settings/types";
import { karaokeLook } from "../lyrics/lyricsSettings";
import type { PlayingLyrics } from "../lyrics/usePlayingLyrics";
import type { MediaCommand, MediaState } from "../api";
import {
  currentWindowLabel,
  listenTaskbarLyricsRequests,
  sendTaskbarLyricsFeed,
  setTaskbarLyricsOpen,
  type TaskbarLyricsFeed,
} from "./api";
import { handleTaskbarLyricsRequest } from "./taskbarLyricsRequest";

const INK = "var(--taskbar-lyrics-ink)";

type FeedSource = {
  settings: IslandSettings;
  mediaState: MediaState;
  lyrics: PlayingLyrics | undefined;
  runMediaCommand: (command: MediaCommand) => Promise<void> | void;
  openMusic: () => void;
  focusIsland?: () => Promise<boolean>;
};

export function taskbarLyricsWanted(settings: IslandSettings): boolean {
  return settings.musicEnabled && settings.lyricsTaskbar && isTauri() && currentWindowLabel() === "main";
}

export function useTaskbarLyricsFeed({ settings, mediaState, lyrics, runMediaCommand, openMusic, focusIsland }: FeedSource) {
  const wanted = taskbarLyricsWanted(settings);
  const lines = lyrics?.lines ?? null;
  const offsetMs = lyrics?.offsetMs ?? 0;
  const look = useMemo(() => karaokeLook(settings, INK), [settings]);
  const even = settings.lyricsKaraokeFallback === "line";
  const karaokeOn = settings.lyricsKaraoke;
  const content = settings.lyricsTaskbarContent;
  const idle = settings.lyricsTaskbarIdle;
  const feed: TaskbarLyricsFeed = useMemo(
    () => ({ state: mediaState, lines, offsetMs, karaoke: karaokeOn ? { even, look } : null, content, idle }),
    [mediaState, lines, offsetMs, karaokeOn, even, look, content, idle],
  );
  const latest = useRef({ feed, runMediaCommand, openMusic, focusIsland });
  latest.current = { feed, runMediaCommand, openMusic, focusIsland };

  useEffect(() => {
    if (!wanted) return;
    void setTaskbarLyricsOpen(true).catch((error) => console.error("Failed to open the taskbar lyrics", error));
    return () => {
      void setTaskbarLyricsOpen(false).catch((error) => console.error("Failed to close the taskbar lyrics", error));
    };
  }, [wanted]);

  useEffect(() => {
    if (!wanted) return;
    let didCancel = false;
    let unlisten: (() => void) | null = null;
    void listenTaskbarLyricsRequests((request) => {
      handleTaskbarLyricsRequest(request, {
        ...latest.current,
        sendFeed: sendTaskbarLyricsFeed,
      });
    })
      .then((nextUnlisten) => {
        if (didCancel) nextUnlisten();
        else unlisten = nextUnlisten;
      })
      .catch((error) => console.error("Failed to listen for the taskbar lyrics", error));
    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, [wanted]);

  useEffect(() => {
    if (wanted) void sendTaskbarLyricsFeed(feed).catch(() => undefined);
  }, [wanted, feed]);
}
