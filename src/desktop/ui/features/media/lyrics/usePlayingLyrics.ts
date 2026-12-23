import type { MediaState } from "../api";
import { trackKey, type LyricLine } from "./lrc";
import { defaultLyricsLeadMs, effectiveLyricsOffsetMs, lyricsSourceKey } from "./sourceOffsets";
import { useLyrics, type LyricsSettings } from "./useLyrics";
import { useSongOffset } from "./useSongOffset";
import { useSourceOffset } from "./useSourceOffset";

export type PlayingLyrics = {
  lines: LyricLine[] | null;
  notFound: boolean;
  failed: boolean;
  retrying: boolean;
  searching: boolean;
  sourced: boolean;
  retry: () => void;
  songOffsetMs: number;
  setSongOffsetMs: (ms: number) => void;
  sourceKey: string | null;
  sourceOffsetMs: number;
  setSourceOffsetMs: (ms: number) => void;
  leadOffsetMs: number;
  offsetMs: number;
};

const NO_SOURCES: LyricsSettings = { lyricsFolder: "", lyricsOnline: false };

export function usePlayingLyrics(
  mediaState: MediaState,
  settings: LyricsSettings & { lyricsOffsetMs: number; lyricsAdaptiveLead?: boolean },
  enabled = true,
): PlayingLyrics {
  const { lines, notFound, failed, retrying, searching, sourced, retry } = useLyrics(mediaState, enabled ? settings : NO_SOURCES);
  const [songOffsetMs, setSongOffsetMs] = useSongOffset(lines ? trackKey(mediaState) : null);
  const sourceKey = lyricsSourceKey(mediaState);
  const [sourceOffsetMs, setSourceOffsetMs] = useSourceOffset(sourceKey);
  const adaptiveLead = settings.lyricsAdaptiveLead === true;
  const estimated = mediaState.positionEstimate !== undefined;
  const leadOffsetMs = defaultLyricsLeadMs(mediaState.sourceApp, adaptiveLead, estimated);
  const offsetMs = effectiveLyricsOffsetMs({
    globalOffsetMs: settings.lyricsOffsetMs,
    adaptiveLead,
    sourceApp: mediaState.sourceApp,
    estimated,
    sourceOffsetMs,
    songOffsetMs,
  });
  return {
    lines,
    notFound,
    failed,
    retrying,
    searching,
    sourced,
    retry,
    songOffsetMs,
    setSongOffsetMs,
    sourceKey,
    sourceOffsetMs,
    setSourceOffsetMs,
    leadOffsetMs,
    offsetMs,
  };
}
