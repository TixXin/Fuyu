import { useEffect, useMemo, useState } from "react";
import type { MediaState } from "../api";
import { lineKaraoke, longestLyric, lyricAt, playbackPosition, playbackRateOf, type LineKaraokeOptions, type LyricLine, type LyricWord } from "./lrc.ts";
import type { KaraokeLook } from "./lyricsSettings";

export type CurrentLyric = {
  text: string | null;
  index: number;
  longest: string;
  song?: boolean;
  intro?: boolean;
  karaoke?: KaraokeLine;
};

export type KaraokeLine = {
  words: LyricWord[];
  positionMs: number;
  sampledAt: number;
  clock: string;
  rate?: number;
  look: KaraokeLook;
};

export type KaraokeOptions = LineKaraokeOptions<KaraokeLook> | null;

const NONE: CurrentLyric = { text: null, index: -1, longest: "" };
const LAST_LINE_MS = 12_000;

export function useCurrentLyric(lines: LyricLine[] | null, mediaState: MediaState, offsetMs: number, active: boolean, karaoke: KaraokeOptions = null): CurrentLyric {
  const [now, setNow] = useState(() => Date.now());
  const on = active && mediaState.playbackStatus === "playing" && lines !== null && lines.length > 0;
  const sampledAt = Math.max(now, mediaState.updatedAt);
  const position = playbackPosition(mediaState, sampledAt) - offsetMs;
  const rate = playbackRateOf(mediaState);
  const found = on && lines ? lyricAt(lines, position) : null;
  const lastAt = lines && lines.length > 0 ? lines[lines.length - 1].timeMs : 0;
  const timedByIsland = mediaState.positionEstimate !== undefined;
  const ended = found !== null && timedByIsland && found.nextAt === null && position >= lastAt + LAST_LINE_MS;
  const at = ended ? null : found;
  const nextAt = found && timedByIsland && found.nextAt === null && !ended ? lastAt + LAST_LINE_MS : found?.nextAt ?? null;

  useEffect(() => {
    setNow(Date.now());
  }, [mediaState.updatedAt, offsetMs, on]);

  useEffect(() => {
    if (!on || nextAt === null) return;
    const timer = window.setTimeout(() => setNow(Date.now()), Math.max(20, (nextAt - position) / rate + 20));
    return () => window.clearTimeout(timer);
  }, [on, nextAt, position, rate]);

  const longest = useMemo(() => (lines ? longestLyric(lines) : ""), [lines]);
  if (!lines || (!at && !ended)) return NONE;
  if (!at || at.index < 0 || !at.text) return { ...NONE, longest, intro: true };
  const line = lineKaraoke(lines[at.index], at.nextAt, karaoke);
  return {
    text: at.text,
    index: at.index,
    longest,
    ...(line && { karaoke: { words: line.words, positionMs: position, sampledAt, clock: `${mediaState.updatedAt}:${offsetMs}:${rate}`, rate, look: line.look } }),
  };
}
