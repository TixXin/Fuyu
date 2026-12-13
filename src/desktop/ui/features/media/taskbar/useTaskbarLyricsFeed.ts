import { useEffect, useMemo } from "react";
import { useIslandSettings } from "../../../lib/settings/useIslandSettings";
import { karaokeLook } from "../lyrics/lyricsSettings";
import { usePlayingLyrics } from "../lyrics/usePlayingLyrics";
import { useMediaState } from "../useMediaState";
import { listenTaskbarLyricsAlign, type TaskbarLyricsFeed } from "./api";

const INK = "var(--taskbar-lyrics-ink)";

export function useTaskbarLyricsFeed() {
  const [settings] = useIslandSettings();
  const { mediaState, runMediaCommand, alignPosition } = useMediaState(settings.musicEnabled);
  const content = settings.lyricsTaskbarContent;
  const lyrics = usePlayingLyrics(mediaState, settings, settings.musicEnabled && content !== "song");
  const lines = lyrics.lines;
  const offsetMs = lyrics.offsetMs;
  const look = useMemo(() => karaokeLook(settings, INK), [settings]);
  const even = settings.lyricsKaraokeFallback === "line";
  const karaokeOn = settings.lyricsKaraoke;
  const idle = settings.lyricsTaskbarIdle;

  useEffect(() => {
    let didCancel = false;
    let unlisten: (() => void) | null = null;
    void listenTaskbarLyricsAlign(alignPosition)
      .then((nextUnlisten) => {
        if (didCancel) nextUnlisten();
        else unlisten = nextUnlisten;
      })
      .catch((error) => console.error("Failed to follow the aligned position", error));
    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, [alignPosition]);

  const feed: TaskbarLyricsFeed = useMemo(
    () => ({ state: mediaState, lines, offsetMs, karaoke: karaokeOn ? { even, look } : null, content, idle }),
    [mediaState, lines, offsetMs, karaokeOn, even, look, content, idle],
  );
  return { feed, runMediaCommand };
}
