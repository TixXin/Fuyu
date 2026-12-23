import { lyricsBeforeAgent, useTextOrder } from "../../lib/settings/collapsedText";
import type { IslandSettings } from "../../lib/settings/types";
import type { MediaState } from "./api";
import { useCurrentLyric, type CurrentLyric } from "./lyrics/useCurrentLyric";
import { usePlayingLyrics, type PlayingLyrics } from "./lyrics/usePlayingLyrics";
import { introLine, songLine } from "./lyrics/songLine";
import { karaokeLook, plainLyricLook } from "./lyrics/lyricsSettings";

type IslandLyricsOptions = {
  page: string;
  barShown: boolean;
  widget?: boolean;
  island?: boolean;
};

export function useIslandLyrics(settings: IslandSettings, mediaState: MediaState, { page, barShown, widget = false, island = true }: IslandLyricsOptions): {
  lyrics: PlayingLyrics;
  lyricLine: CurrentLyric | null;
} {
  const onIsland = island && settings.musicEnabled && settings.lyricsOnIsland;
  const { order } = useTextOrder(settings.lyricsIslandPriority);
  const lyrics = usePlayingLyrics(mediaState, settings, onIsland || page === "music" || widget);
  const karaoke = { even: settings.lyricsKaraokeFallback === "line", look: settings.lyricsKaraoke ? karaokeLook(settings) : null, plain: plainLyricLook(settings) };
  const current = useCurrentLyric(lyrics.lines, mediaState, lyrics.offsetMs, onIsland && barShown, karaoke);
  if (current.text) return { lyrics, lyricLine: current };
  if (current.intro) return { lyrics, lyricLine: introLine(mediaState, settings.lyricsIntro, current.longest) ?? { ...current, text: null } };
  const song = onIsland && barShown && lyricsBeforeAgent(order) ? songLine(mediaState, lyrics.notFound || (lyrics.failed && !lyrics.retrying)) : null;
  return { lyrics, lyricLine: song };
}
