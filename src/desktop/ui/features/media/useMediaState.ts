import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useErrorText } from "../../i18n";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { getMediaState, seekMedia, sendMediaCommand, type AudioLevel, type MediaCommand, type MediaPlaybackStatus, type MediaSessionChange, type MediaState } from "./api";
import { clampSeekMs } from "./seek";
import { audioPeakStore } from "./audioPeakStore";
import { DEFAULT_MEDIA_STATE, isSameMediaState } from "./mediaState";
import { playbackPosition } from "./lyrics/lrc";
import { alignClock, clockPosition, hasTimeline, holdIntentTimeline, holdSeekTimeline, keepIslandTimeline, NO_CLOCK, settleClockAt, startClockAt, type SeekHold, type TrackClock } from "./trackClock";
import { useMediaSessionChanges } from "./useMediaSessionChanges";
import { followPlayed, pickEffectiveMediaTarget } from "./sourcePriority";
import { createRefreshQueue } from "./refreshQueue.ts";
import { loadLastPlayedSource } from "./storage";
import { useLastPlayedSource } from "./useLastPlayedSource";
import { useMusicSourcePriority } from "./useMusicSourcePriority";

const FALLBACK_POLL_MS = 60_000;

export function useMediaState(enabled = true) {
  const errorText = useErrorText();
  const [mediaState, setMediaState] =
    useState<MediaState>(DEFAULT_MEDIA_STATE);
  const [isMediaTrackChanging, setIsMediaTrackChanging] = useState(false);
  const [mediaCommandError, setMediaCommandError] = useState<string | null>(
    null,
  );
  const mediaStateRef = useRef(mediaState);
  mediaStateRef.current = mediaState;
  const mediaTargetRef = useRef<string | null>(null);
  const isRunningMediaCommand = useRef(false);
  const trackClock = useRef<TrackClock>(NO_CLOCK);
  const mediaPlaybackIntent = useRef<{
    status: MediaPlaybackStatus;
    expiresAt: number;
    holdPosition: boolean;
  } | null>(null);
  const seekHold = useRef<SeekHold | null>(null);
  const { musicSourcePriority, reorderMusicSource, removeMusicSource } =
    useMusicSourcePriority(mediaState.sessions);
  const { lastPlayed, rememberPlayed, noteListSize, forgetEmptyList } = useLastPlayedSource();
  const enabledRef = useRef(enabled);
  enabledRef.current = enabled;
  const switchedOff = useRef(0);

  const [refreshMediaState] = useState(() => createRefreshQueue<MediaSessionChange>(async (change) => {
    const askedAt = switchedOff.current;
    try {
      const nextMediaState = await getMediaState(
        mediaTargetRef.current ?? undefined,
      );

      if (!enabledRef.current || askedAt !== switchedOff.current) {
        return;
      }

      noteListSize(nextMediaState.sessions.length);

      const now = Date.now();
      const intent = mediaPlaybackIntent.current;
      const intentActive = intent !== null && now < intent.expiresAt;
      const holdPosition = intentActive && intent.holdPosition;
      const playbackStatus = intentActive
        ? intent.status
        : nextMediaState.playbackStatus;

      if (intent && now >= intent.expiresAt) {
        mediaPlaybackIntent.current = null;
      }

      const untimed = nextMediaState.title && !hasTimeline(nextMediaState)
        ? `${nextMediaState.sourceApp ?? ""}\u001f${nextMediaState.title}\u001f${nextMediaState.artist ?? ""}`
        : null;
      const event = change && (change.sessionId === null || change.sessionId === nextMediaState.activeSessionId) ? change : null;
      const playing = playbackStatus === "playing";
      trackClock.current = !untimed
        ? NO_CLOCK
        : event?.kind === "track"
          ? startClockAt(trackClock.current, untimed, playing, event.at, now)
          : settleClockAt(trackClock.current, untimed, playing, event ? event.at : now, now);
      const timeline = untimed
        ? { positionMs: clockPosition(trackClock.current, now), updatedAt: now, playbackRate: 1, positionEstimate: trackClock.current.fromStart ? "timed" as const : "unsure" as const }
        : {};

      const audioActive = audioPeakStore.mergeSnapshot(
        nextMediaState.audioPeak,
        nextMediaState.audioActive,
        playbackStatus === "paused",
      );

      setMediaState((currentState) => {
        const merged: MediaState = holdSeekTimeline({
          ...(holdPosition ? holdIntentTimeline(nextMediaState, currentState) : nextMediaState),
          ...timeline,
          audioActive,
          audioPeak: 0,
          playbackStatus,
        }, seekHold.current, Date.now());

        if (isSameMediaState(currentState, merged)) {
          return currentState;
        }

        return merged;
      });
    } catch (error) {
      console.error("Failed to read media state", error);
      audioPeakStore.set(0);
      setMediaState(DEFAULT_MEDIA_STATE);
    }
  }));

  const runMediaCommand = useCallback(
    async (command: MediaCommand) => {
      if (isRunningMediaCommand.current) {
        return;
      }

      const target = mediaTargetRef.current ?? undefined;
      const isPlayPause = command === "media_play_pause";
      const isTrackChange =
        command === "media_next" || command === "media_previous";
      const isTransport = isPlayPause || isTrackChange;
      if (isTransport && mediaStateRef.current.canPlayPause === false) {
        return;
      }

      const intendedStatus: MediaPlaybackStatus = isPlayPause
        ? mediaState.playbackStatus === "playing"
          ? "paused"
          : "playing"
        : mediaState.playbackStatus;

      if (isTransport) {
        mediaPlaybackIntent.current = {
          status: intendedStatus,
          expiresAt: Date.now() + (isPlayPause ? 1200 : 1800),
          holdPosition: isPlayPause,
        };

        if (isPlayPause) {
          if (intendedStatus === "paused") {
            audioPeakStore.set(0);
          }
          setMediaState((currentState) => ({
            ...currentState,
            available: intendedStatus === "playing" || currentState.available,
            audioActive:
              intendedStatus === "playing" && currentState.audioActive,
            audioPeak: 0,
            playbackStatus: intendedStatus,
            positionMs: Math.round(playbackPosition(currentState, Date.now())),
            updatedAt: Date.now(),
          }));
        }
      }

      isRunningMediaCommand.current = true;
      setIsMediaTrackChanging(isTrackChange);
      setMediaCommandError(null);
      try {
        const nextMediaState = await sendMediaCommand(command, target);

        const refused = isTransport && nextMediaState.canPlayPause === false;
        if (refused) {
          mediaPlaybackIntent.current = null;
        }

        if (!isTransport || refused) {
          audioPeakStore.mergeSnapshot(
            nextMediaState.audioPeak,
            nextMediaState.audioActive,
            nextMediaState.playbackStatus === "paused",
          );
          setMediaState((currentState) => {
            const settled = { ...keepIslandTimeline(nextMediaState, currentState), audioPeak: 0 };
            return isSameMediaState(currentState, settled) ? currentState : settled;
          });
          return;
        }

        if (intendedStatus === "paused") {
          audioPeakStore.set(0);
        } else {
          audioPeakStore.mergeSnapshot(nextMediaState.audioPeak, nextMediaState.audioActive, false);
        }

        setMediaState((currentState) => {
          const timed = keepIslandTimeline(nextMediaState, currentState);
          const settled = isPlayPause ? holdIntentTimeline(timed, currentState) : timed;
          if (intendedStatus === "paused") {
            return {
              ...settled,
              audioActive: false,
              audioPeak: 0,
              playbackStatus: intendedStatus,
            };
          }

          return {
            ...settled,
            audioActive:
              nextMediaState.audioActive || currentState.audioActive,
            audioPeak: 0,
            playbackStatus: intendedStatus,
          };
        });
      } catch (error) {
        console.error(`Failed to run media command: ${command}`, error);
        setMediaCommandError(errorText(error));
        mediaPlaybackIntent.current = null;
        await refreshMediaState();
      } finally {
        isRunningMediaCommand.current = false;
        setIsMediaTrackChanging(false);
      }
    },
    [errorText, mediaState.playbackStatus, refreshMediaState],
  );

  const applyAudioLevel = useCallback((audioLevel: AudioLevel) => {
    const intent = mediaPlaybackIntent.current;
    const isPauseIntent =
      intent !== null &&
      Date.now() < intent.expiresAt &&
      intent.status === "paused";
    const current = mediaStateRef.current;

    if (current.playbackStatus === "paused" || isPauseIntent) {
      audioPeakStore.set(0);
      if (current.playbackStatus === "paused" && !current.audioActive) {
        return;
      }
      setMediaState((prev) =>
        prev.playbackStatus === "paused" && !prev.audioActive
          ? prev
          : { ...prev, audioActive: false, audioPeak: 0, playbackStatus: "paused" },
      );
      return;
    }

    const audioActive = audioPeakStore.sample(audioLevel.peak, audioLevel.active);
    if (current.audioActive === audioActive) {
      return;
    }
    setMediaState((prev) => (prev.audioActive === audioActive ? prev : { ...prev, audioActive, audioPeak: 0 }));
  }, []);

  useMediaSessionChanges(enabled, refreshMediaState);

  useEffect(() => {
    if (!enabled) {
      switchedOff.current += 1;
      forgetEmptyList();
      audioPeakStore.set(0);
      setMediaState(DEFAULT_MEDIA_STATE);
      return;
    }

    void refreshMediaState();

    return visibilityInterval(() => {
      void refreshMediaState();
    }, FALLBACK_POLL_MS);
  }, [enabled, forgetEmptyList, refreshMediaState]);

  const effectiveMediaTarget = useMemo(
    () => pickEffectiveMediaTarget(mediaState.sessions, musicSourcePriority, lastPlayed),
    [lastPlayed, musicSourcePriority, mediaState.sessions],
  );

  const seenSessions = useRef(mediaState.sessions);
  useEffect(() => {
    const before = seenSessions.current;
    seenSessions.current = mediaState.sessions;
    if (mediaState.sessions.length === 0) return;
    rememberPlayed(followPlayed(loadLastPlayedSource(), before, mediaState.sessions, effectiveMediaTarget));
  }, [effectiveMediaTarget, mediaState.sessions, rememberPlayed]);

  useEffect(() => {
    if (!enabled || mediaTargetRef.current === effectiveMediaTarget) {
      return;
    }
    mediaTargetRef.current = effectiveMediaTarget;
    mediaPlaybackIntent.current = null;
    void refreshMediaState();
  }, [effectiveMediaTarget, enabled, refreshMediaState]);

  const seekTo = useCallback(
    async (positionMs: number) => {
      const current = mediaStateRef.current;
      if (!current.canSeek || current.durationMs <= 0) return;
      const targetMs = clampSeekMs(positionMs, current.durationMs);
      const target = mediaTargetRef.current ?? undefined;
      const now = Date.now();
      setMediaCommandError(null);
      seekHold.current = { title: current.title, artist: current.artist, sourceApp: current.sourceApp, positionMs: targetMs, at: now };
      setMediaState((prev) => ({
        ...prev,
        positionMs: targetMs,
        updatedAt: now,
      }));
      try {
        const nextMediaState = await seekMedia(targetMs, target);
        audioPeakStore.mergeSnapshot(
          nextMediaState.audioPeak,
          nextMediaState.audioActive,
          nextMediaState.playbackStatus === "paused",
        );
        setMediaState((prev) => {
          const settled = holdSeekTimeline({ ...keepIslandTimeline(nextMediaState, prev), audioPeak: 0 }, seekHold.current, Date.now());
          return isSameMediaState(prev, settled) ? prev : settled;
        });
      } catch (error) {
        seekHold.current = null;
        console.error("Failed to seek media", error);
        setMediaCommandError(errorText(error));
        await refreshMediaState();
      }
    },
    [errorText, refreshMediaState],
  );

  const alignPosition = useCallback((positionMs: number) => {
    if (trackClock.current.key === null) return;
    const now = Date.now();
    trackClock.current = alignClock(trackClock.current, positionMs, now);
    setMediaState((current) => ({ ...current, positionMs: Math.max(0, positionMs), updatedAt: now, positionEstimate: "timed" }));
  }, []);

  return useMemo(() => ({
    mediaState,
    alignPosition,
    applyAudioLevel,
    isMediaTrackChanging,
    mediaCommandError,
    musicSourcePriority,
    runMediaCommand,
    seekTo,
    reorderMusicSource,
    removeMusicSource,
  }), [
    mediaState,
    alignPosition,
    applyAudioLevel,
    isMediaTrackChanging,
    mediaCommandError,
    musicSourcePriority,
    runMediaCommand,
    seekTo,
    reorderMusicSource,
    removeMusicSource,
  ]);
}
