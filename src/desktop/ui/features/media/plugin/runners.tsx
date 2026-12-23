import { useCallback, useMemo, useState, type Dispatch, type SetStateAction } from "react";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";
import { ISLAND_SIDE_COVER_HEIGHT, ISLAND_SIDE_ROW_HEIGHT, type IslandContribution } from "../../plugin-kernel/islandContributions";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandAction, useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { useTextRanks } from "../../plugin-kernel/useTextRanks";
import { useAudible } from "../useAudible";
import { useAudioLevel } from "../useAudioLevel";
import { coverAccentVariables, useCoverColor } from "../useCoverColor";
import { useIslandLyrics } from "../useIslandLyrics";
import { useMediaState } from "../useMediaState";
import { usePublishTrackArt } from "../usePublishTrackArt";
import { useTaskbarLyricsLink } from "../taskbar/useTaskbarLyricsLink";
import { demoMediaState } from "./demo";
import { mediaIsland, useLyricWidgetsShown, type LyricsViewPatch } from "./islandState";
import { lyricLineContribution } from "./lyricLine";
import { playbackContribution } from "./playbackContribution";
import { OWNER } from "./owner.ts";

type RunnerProps = {
  mode: string;
  barMode?: string;
  isTucked: boolean;
  page: string;
  barText: boolean;
  settings: IslandSettings;
  setSettings: Dispatch<SetStateAction<IslandSettings>>;
  features: { music: boolean };
  demo: { active: boolean; startedAt: number };
  background: string;
  accent: string | null;
  openIslandPage: (page: "music") => void;
  openExternalPage?: (page: "music") => void;
  widgetsOnly?: boolean;
  covered?: boolean;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");

function MediaRunner({ mode, barMode = mode, isTucked, page, barText, settings, setSettings, features, demo, background, accent, openIslandPage, openExternalPage, widgetsOnly = false, covered = false }: RunnerProps) {
  const t = useTranslation();
  const live = useMediaState(settings.musicEnabled);
  const demoState = useMemo(() => (demo.active ? demoMediaState(t.onboarding.demo, demo.startedAt) : null), [demo.active, demo.startedAt, t]);
  const media = useMemo(() => (demoState && live.mediaState.playbackStatus !== "playing" ? { ...live, mediaState: demoState } : live), [demoState, live]);
  const { mediaState, runMediaCommand } = media;
  const lyricWidgets = useLyricWidgetsShown();
  const [seen, setSeen] = useState(mediaState);
  if (widgetsOnly && !covered && seen !== mediaState) setSeen(mediaState);
  const { lyrics, lyricLine } = useIslandLyrics(settings, covered ? seen : mediaState, { page, barShown: barMode === "collapsed" && !isTucked && barText, widget: lyricWidgets, island: !widgetsOnly });
  const waveformVisible = !isTucked && (barMode === "collapsed" || (mode === "expanded" && page === "music" && !lyrics.lines));
  useAudioLevel(
    live.applyAudioLevel,
    settings.musicEnabled && waveformVisible && (live.mediaState.playbackStatus === "playing" || live.mediaState.audioActive),
  );
  const audible = useAudible(mediaState.audioActive);
  const playing = mediaState.playbackStatus === "playing";
  const coverOn = settings.musicEnabled && settings.lyricsCoverColor;
  const glassCover = settings.appearanceMode === "liquidGlass" && settings.musicEnabled && settings.glassColorSource === "cover";
  const coverColor = useCoverColor(mediaState.thumbnail, coverOn || glassCover);
  const sideCover = settings.sideMusicCover;
  const sideLyric = settings.sideHeightMode !== "content" && Boolean(lyricLine?.text);
  const centerLyric = settings.lyricsIslandCenter;
  usePublishTrackArt(live.mediaState, settings.musicEnabled);
  const alignPosition = useTaskbarLyricsLink(settings, openExternalPage ? () => openExternalPage("music") : null, media.alignPosition);
  const onLyricsViewChange = useCallback((patch: LyricsViewPatch) => {
    setSettings?.((current) => ({ ...current, ...patch }));
  }, [setSettings]);
  mediaIsland.useProvide(useMemo(() => ({ media: { ...media, alignPosition }, lyrics, lyricLine, centerLyric, sideCover, sideLyric, onLyricsViewChange }), [media, alignPosition, lyrics, lyricLine, centerLyric, sideCover, sideLyric, onLyricsViewChange]));
  useIslandAction("media.previous", () => void runMediaCommand("media_previous"));
  useIslandAction("media.play-pause", () => void runMediaCommand("media_play_pause"));
  useIslandAction("media.next", () => void runMediaCommand("media_next"));
  useIslandAction("media.open-page", () => openIslandPage("music"));
  const list: IslandContribution[] = [];
  const ranks = useTextRanks(settings.lyricsIslandPriority);
  const line = lyricLineContribution(lyricLine, ranks.lyrics, t);
  if (line) list.push(line);
  if (settings.autoTuckHoldMusic && settings.musicEnabled && playing) list.push({ kind: "hold", reason: "media.playing" });
  if (features.music && (mediaState.available || mediaState.audioActive)) {
    list.push({ kind: "side", item: "music", height: sideCover && mediaState.thumbnail ? ISLAND_SIDE_COVER_HEIGHT : ISLAND_SIDE_ROW_HEIGHT, grow: sideLyric });
  }
  if (features.music && audible) list.push({ kind: "hint", key: "media.audible" });
  if (playing) list.push({ kind: "hint", key: "media.playing" });
  const playback = features.music ? playbackContribution(mediaState) : null;
  if (playback) list.push(playback);
  if (features.music && (playing || (mediaState.available && Boolean(mediaState.title?.trim())))) {
    const trackTitle = mediaState.title?.trim() || t.island.music;
    const artistLine = [mediaState.artist, mediaState.album].map((part) => part?.trim()).filter(Boolean).join(" · ");
    const lyricText = playing ? lyricLine?.text?.trim() : "";
    list.push({
      kind: "hoverCard",
      id: "music:now-playing",
      category: "music",
      priority: playing ? 65 : 35,
      page: "music",
      title: trackTitle,
      subtitle: lyricText || artistLine || t.island.music,
      cover: mediaState.thumbnail ?? null,
      chips: "music",
      ...(mediaState.canPlayPause === false ? {} : {
        actionId: "media.play-pause",
        actionLabel: playing ? t.island.hoverPreviewCard.pause : t.island.hoverPreviewCard.play,
        actionIcon: playing ? "pause" as const : "play" as const,
        secondaryActionId: "media.next",
        secondaryActionLabel: t.island.hoverPreviewCard.nextTrack,
        secondaryActionIcon: "next" as const,
      }),
    });
  }
  if (coverOn) list.push({ kind: "style", vars: coverAccentVariables(coverColor, background, accent), className: "cover-color" });
  if (glassCover && playing && coverColor) list.push({ kind: "style", tint: coverColor });
  useIslandContributions(OWNER, "media.island", list);
  return null;
}

runnerSlot.add({ id: "media.runner", component: MediaRunner }, OWNER);
