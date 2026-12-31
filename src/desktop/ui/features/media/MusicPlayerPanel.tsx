import { ChevronRight, Music2, Pause, Play, RefreshCcw, RefreshCw, Settings, SkipBack, SkipForward, SlidersHorizontal } from "lucide-react";
import { AudioOutputPicker } from "../../components/audio-outputs/AudioOutputPicker";
import { RowMenu, type RowMenuGroup } from "../../components/list/RowMenu";
import { ViewPillContent } from "../../components/list/ViewPill";
import { useTranslation } from "../../i18n";
import { useMediaSource } from "./useMediaSource.ts";
import type { MediaState } from "./api";
import { MediaWaveform } from "./MediaWaveform";
import { MusicProgress } from "./MusicProgress";
import { LyricsView } from "./lyrics/LyricsView";
import type { LyricsSettings } from "./lyrics/useLyrics";
import type { LyricsIntro } from "./lyrics/lyricsSettings";
import { LyricsOffsetControl } from "./lyrics/LyricsOffsetControl";
import { suggestsChineseSources } from "./lyrics/chineseHint";
import { usePlayingLyrics, type PlayingLyrics } from "./lyrics/usePlayingLyrics";
import type { LyricsViewPatch } from "./plugin/islandState";
import { useTaskbarAvailable } from "./taskbar/useTaskbarAvailable";
import "./MusicPlayerPanel.css";
import "./MusicOnyx.css";

const NO_LYRICS = { lyricsFolder: "", lyricsOnline: false, lyricsOffsetMs: 0 };
const LYRICS_INTROS: readonly LyricsIntro[] = ["todo", "song", "note"];
const isNetEase = (sourceApp: string | null) => /cloudmusic|163music/i.test(sourceApp ?? "");

export function MusicPlayerPanel({
  mediaState,
  isTrackChanging,
  commandError,
  onOpenSettings,
  onPlayPause,
  onNext,
  onPrevious,
  onSeek,
  lyricsSettings = NO_LYRICS,
  lyrics: shared,
  onAlignLyrics,
  onLyricsViewChange,
}: {
  mediaState: MediaState;
  isTrackChanging: boolean;
  commandError: string | null;
  onOpenSettings: () => void;
  onPlayPause: () => void;
  onNext: () => void;
  onPrevious: () => void;
  onSeek?: (positionMs: number) => void;
  lyricsSettings?: LyricsSettings & {
    lyricsOffsetMs: number;
    lyricsAdaptiveLead?: boolean;
    lyricsIntro?: LyricsIntro;
    lyricsOnIsland?: boolean;
    lyricsTaskbar?: boolean;
    lyricsKaraoke?: boolean;
    lyricsCoverColor?: boolean;
    musicWheelReverse?: boolean;
  };
  lyrics?: PlayingLyrics;
  onAlignLyrics?: (positionMs: number) => void;
  onLyricsViewChange?: (patch: LyricsViewPatch) => void;
}) {
  const t = useTranslation();
  const taskbarAvailable = useTaskbarAvailable();
  const isPlaying = mediaState.playbackStatus === "playing";
  const hasTrack = Boolean(mediaState.title);
  const own = usePlayingLyrics(mediaState, lyricsSettings, !shared);
  const { lines: lyrics, notFound, failed: lyricsFailed, retrying: lyricsRetrying, searching: lyricsSearching, retry: retryLyrics, songOffsetMs, setSongOffsetMs, sourceKey, sourceOffsetMs, setSourceOffsetMs, offsetMs } = shared ?? own;
  const chineseHint = suggestsChineseSources(mediaState, lyricsSettings, notFound);
  const showLyricsStatus = !lyrics && (notFound || lyricsFailed || lyricsSearching);
  const lyricsStatusText = lyricsSearching
    ? t.music.lyricsStatus.searching
    : lyricsRetrying
      ? t.music.lyricsStatus.retrying
      : lyricsFailed
        ? t.music.lyricsStatus.failed
        : t.music.lyricsStatus.notFound;

  const estimate = mediaState.positionEstimate;
  const source = useMediaSource(mediaState).label;
  const trackTitle = mediaState.title ?? (mediaState.available ? source : null) ?? t.music.noMedia;

  const controlUnsure = mediaState.available && mediaState.canPlayPause === false;
  const prevDisabled = mediaState.available && !mediaState.canPrevious;
  const nextDisabled = mediaState.available && !mediaState.canNext;

  const meta = [hasTrack ? (mediaState.artist ?? t.music.unknownArtist) : null, hasTrack ? source : null].filter(Boolean).join(" · ");
  const lyricsIntro = lyricsSettings.lyricsIntro ?? "todo";
  const lyricsOnIsland = lyricsSettings.lyricsOnIsland !== false;
  const lyricsTaskbar = lyricsSettings.lyricsTaskbar === true;
  const lyricsKaraoke = lyricsSettings.lyricsKaraoke !== false;
  const lyricsCoverColor = lyricsSettings.lyricsCoverColor === true;
  const viewMenu = t.music.viewMenu;
  const lyricsViewGroups: RowMenuGroup[] = [
    {
      key: "display",
      label: viewMenu.displayGroup,
      selection: "checkbox",
      keepOpen: true,
      items: [
        { key: "on-island", label: viewMenu.onIsland, selected: lyricsOnIsland, onSelect: () => onLyricsViewChange?.({ lyricsOnIsland: !lyricsOnIsland }) },
        ...(taskbarAvailable || lyricsTaskbar ? [{ key: "taskbar", label: viewMenu.taskbar, selected: lyricsTaskbar, onSelect: () => onLyricsViewChange?.({ lyricsTaskbar: !lyricsTaskbar }) }] : []),
        { key: "karaoke", label: viewMenu.karaoke, selected: lyricsKaraoke, onSelect: () => onLyricsViewChange?.({ lyricsKaraoke: !lyricsKaraoke }) },
        { key: "cover-color", label: viewMenu.coverColor, selected: lyricsCoverColor, onSelect: () => onLyricsViewChange?.({ lyricsCoverColor: !lyricsCoverColor }) },
      ],
    },
    {
      key: "intro",
      label: viewMenu.introGroup,
      selection: "radio",
      keepOpen: true,
      items: LYRICS_INTROS.map((mode) => ({
        key: `intro:${mode}`,
        label: viewMenu.intro[mode],
        selected: lyricsIntro === mode,
        onSelect: () => onLyricsViewChange?.({ lyricsIntro: mode }),
      })),
    },
  ];
  const hasCustomLyricsView = lyricsTaskbar || lyricsCoverColor || lyricsIntro !== "todo" || !lyricsOnIsland || !lyricsKaraoke;

  return (
    <section
      className={mediaState.available ? "music-player" : "music-player music-player--empty"}
      aria-label={t.music.playerLabel}
      onClick={(event) => event.stopPropagation()}
    >
      <header className="music-player__head">
        <div className="music-player__artwork" aria-hidden="true">
          {mediaState.thumbnail ? <img src={mediaState.thumbnail} alt="" draggable={false} /> : <Music2 size={24} strokeWidth={1.7} />}
        </div>
        <div className="music-player__meta">
          <span className="music-player__track">{trackTitle}</span>
          {meta && <span className="music-player__artist">{meta}</span>}
        </div>
        {chineseHint && (
          <button className="music-player__lyrics-hint" type="button" aria-label={t.music.lyricsChineseHint.label} onClick={onOpenSettings}>
            {t.music.lyricsChineseHint.text}
          </button>
        )}
        <span className="music-player__tune">
          {lyrics && (
            <LyricsOffsetControl
              offsetMs={songOffsetMs}
              onChange={setSongOffsetMs}
              sourceOffsetMs={sourceOffsetMs}
              sourceName={source ?? mediaState.sourceApp}
              onSourceChange={sourceKey ? setSourceOffsetMs : undefined}
            />
          )}
          {onLyricsViewChange && (
            <RowMenu label={viewMenu.label} groups={lyricsViewGroups} buttonClassName="island-view-pill music-player__view-pill">
              <ViewPillContent
                icon={<SlidersHorizontal size={12} strokeWidth={2} aria-hidden="true" />}
                label={viewMenu.short}
                activeDot={hasCustomLyricsView}
              />
            </RowMenu>
          )}
          <button className="music-icon-button" type="button" aria-label={t.music.openSettings} onClick={onOpenSettings}>
            <Settings size={15} strokeWidth={2.2} />
          </button>
          <AudioOutputPicker variant="music" />
        </span>
      </header>

      {commandError && (
        <p className="music-player__error" role="alert">
          {t.music.controlFailed}
        </p>
      )}

      <div className="music-player__stage">
        {lyrics ? (
          <LyricsView lines={lyrics} mediaState={mediaState} offsetMs={offsetMs} intro={lyricsSettings.lyricsIntro} onPickLine={estimate ? onAlignLyrics : undefined} />
        ) : (
          <>
            <MediaWaveform playing={isPlaying || mediaState.audioActive} audioPeak={mediaState.audioPeak > 0 ? mediaState.audioPeak : undefined} />
            {showLyricsStatus && (
              <div className="music-player__lyrics-status" role={lyricsFailed ? "alert" : "status"}>
                <span className={lyricsFailed ? "music-player__lyrics-state music-player__lyrics-state--error" : "music-player__lyrics-state"}>
                  {lyricsStatusText}
                </span>
                <button
                  className="music-player__lyrics-retry"
                  type="button"
                  disabled={lyricsSearching}
                  aria-busy={lyricsSearching || undefined}
                  aria-label={t.music.lyricsStatus.retryLabel}
                  onClick={retryLyrics}
                >
                  <RefreshCw size={11} strokeWidth={2.3} aria-hidden="true" />
                  <span>{t.music.lyricsStatus.retry}</span>
                </button>
              </div>
            )}
          </>
        )}
      </div>

      {mediaState.durationMs > 0 ? (
        <MusicProgress mediaState={mediaState} onSeek={onSeek} reverseWheel={lyricsSettings.musicWheelReverse === true} />
      ) : estimate && lyrics ? (
        <p className="music-player__estimate">
          <span>{estimate === "unsure" ? t.music.estimate.unsure : t.music.estimate.timed}</span>
          {isNetEase(mediaState.sourceApp) && (
            <button className="music-player__estimate-link" type="button" onClick={onOpenSettings}>
              {t.music.estimate.inflink}
              <ChevronRight size={11} strokeWidth={2.4} aria-hidden="true" />
            </button>
          )}
        </p>
      ) : null}

      {controlUnsure && (
        <p className="music-player__estimate" role="status">
          {t.music.controlUnsure}
        </p>
      )}

      <div className="music-player__controls">
        <button className="music-control-button" type="button" aria-label={t.music.previousTrack} disabled={prevDisabled} onClick={onPrevious}>
          <SkipBack size={18} strokeWidth={2.2} />
        </button>
        <button
          className="music-control-button music-control-button--primary"
          type="button"
          aria-label={isPlaying ? t.music.pause : t.music.play}
          aria-busy={isTrackChanging}
          disabled={controlUnsure}
          onClick={onPlayPause}
        >
          {isTrackChanging ? (
            <RefreshCcw className="music-control-button__track-change" size={16} strokeWidth={2.4} />
          ) : isPlaying ? (
            <Pause size={17} strokeWidth={2.5} />
          ) : (
            <Play size={17} strokeWidth={2.5} />
          )}
        </button>
        <button className="music-control-button" type="button" aria-label={t.music.nextTrack} disabled={nextDisabled} onClick={onNext}>
          <SkipForward size={18} strokeWidth={2.2} />
        </button>
      </div>
    </section>
  );
}
