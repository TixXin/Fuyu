import { ChevronRight, Music2, Pause, Play, RefreshCcw, RefreshCw, Settings, SkipBack, SkipForward } from "lucide-react";
import { AudioOutputPicker } from "../../components/audio-outputs/AudioOutputPicker";
import { useLocale, useTranslation } from "../../i18n";
import { playerName } from "./playerNames.ts";
import type { MediaState } from "./api";
import { MediaWaveform } from "./MediaWaveform";
import { MusicProgress } from "./MusicProgress";
import { LyricsView } from "./lyrics/LyricsView";
import type { LyricsSettings } from "./lyrics/useLyrics";
import type { LyricsIntro } from "./lyrics/lyricsSettings";
import { LyricsOffsetControl } from "./lyrics/LyricsOffsetControl";
import { suggestsChineseSources } from "./lyrics/chineseHint";
import { usePlayingLyrics, type PlayingLyrics } from "./lyrics/usePlayingLyrics";
import "./MusicPlayerPanel.css";

const NO_LYRICS = { lyricsFolder: "", lyricsOnline: false, lyricsOffsetMs: 0 };
const isNetEase = (sourceApp: string | null) => /cloudmusic|163music/i.test(sourceApp ?? "");

export function MusicPlayerPanel({
  mediaState,
  isTrackChanging,
  commandError,
  onOpenSettings,
  onPlayPause,
  onNext,
  onPrevious,
  lyricsSettings = NO_LYRICS,
  lyrics: shared,
  onAlignLyrics,
}: {
  mediaState: MediaState;
  isTrackChanging: boolean;
  commandError: string | null;
  onOpenSettings: () => void;
  onPlayPause: () => void;
  onNext: () => void;
  onPrevious: () => void;
  lyricsSettings?: LyricsSettings & { lyricsOffsetMs: number; lyricsAdaptiveLead?: boolean; lyricsIntro?: LyricsIntro };
  lyrics?: PlayingLyrics;
  onAlignLyrics?: (positionMs: number) => void;
}) {
  const t = useTranslation();
  const { locale } = useLocale();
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
  const sourceId = mediaState.sessions.find((session) => session.id === mediaState.activeSessionId)?.label ?? null;
  const source = sourceId === null ? null : playerName(sourceId, locale);
  const trackTitle = mediaState.title ?? (mediaState.available ? source : null) ?? t.music.noMedia;

  const prevDisabled = mediaState.available && !mediaState.canPrevious;
  const nextDisabled = mediaState.available && !mediaState.canNext;

  const meta = [hasTrack ? (mediaState.artist ?? t.music.unknownArtist) : null, hasTrack ? source : null].filter(Boolean).join(" · ");

  return (
    <section className={mediaState.available ? "music-player" : "music-player music-player--empty"} aria-label={t.music.playerLabel}>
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
        <MusicProgress mediaState={mediaState} />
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

      <div className="music-player__controls">
        <button className="music-control-button" type="button" aria-label={t.music.previousTrack} disabled={prevDisabled} onClick={onPrevious}>
          <SkipBack size={18} strokeWidth={2.2} />
        </button>
        <button
          className="music-control-button music-control-button--primary"
          type="button"
          aria-label={isPlaying ? t.music.pause : t.music.play}
          aria-busy={isTrackChanging}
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
