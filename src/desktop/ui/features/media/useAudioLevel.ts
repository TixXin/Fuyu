import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { getAudioLevel, type AudioLevel, type MediaPlaybackStatus } from "./api";
import { audioPeakStore } from "./audioPeakStore";
import { AUDIO_ACTIVE_THRESHOLD, AUDIO_SILENCE_HOLD_MS } from "./mediaState";

export type MediaPlaybackIntent = { status: MediaPlaybackStatus; expiresAt: number };

const noopSubscribe = () => () => {};

export function useAudioPeak(override?: number): number {
  const hasOverride = override !== undefined;
  const live = useSyncExternalStore(
    hasOverride ? noopSubscribe : audioPeakStore.subscribe,
    hasOverride ? () => override : audioPeakStore.get,
    hasOverride ? () => override : audioPeakStore.get,
  );
  return hasOverride ? override : live;
}

export function useAudioSilent(playing: boolean, override?: number): boolean {
  const hasOverride = override !== undefined;
  const storeSilent = useSyncExternalStore(
    hasOverride ? noopSubscribe : audioPeakStore.subscribe,
    hasOverride ? () => false : audioPeakStore.isSilent,
    hasOverride ? () => false : audioPeakStore.isSilent,
  );
  const overrideActive = hasOverride && Number.isFinite(override) && override >= AUDIO_ACTIVE_THRESHOLD;
  const [overrideSilent, setOverrideSilent] = useState(() => !playing);

  useEffect(() => {
    if (!hasOverride) return;
    if (!playing) {
      setOverrideSilent(true);
      return;
    }
    if (overrideActive) {
      setOverrideSilent(false);
      return;
    }
    setOverrideSilent(false);
    const timer = window.setTimeout(() => setOverrideSilent(true), AUDIO_SILENCE_HOLD_MS);
    return () => window.clearTimeout(timer);
  }, [hasOverride, overrideActive, playing]);

  if (!playing) return true;
  if (!hasOverride) return storeSilent;
  return overrideActive ? false : overrideSilent;
}

export function useAudioLevel(
  onAudioLevel: (level: AudioLevel) => void,
  enabled = true,
) {
  const isRefreshingAudioLevel = useRef(false);
  const latestHandler = useRef(onAudioLevel);
  latestHandler.current = onAudioLevel;

  useEffect(() => {
    if (!enabled) {
      return;
    }

    let didCancel = false;

    const refreshAudioLevel = async () => {
      if (didCancel || isRefreshingAudioLevel.current) {
        return;
      }

      isRefreshingAudioLevel.current = true;

      try {
        const audioLevel = await getAudioLevel();
        if (!didCancel) {
          latestHandler.current(audioLevel);
        }
      } catch (error) {
        console.error("Failed to read audio level", error);
      } finally {
        isRefreshingAudioLevel.current = false;
      }
    };

    void refreshAudioLevel();

    const stop = visibilityInterval(() => {
      void refreshAudioLevel();
    }, 500);

    return () => {
      didCancel = true;
      stop();
    };
  }, [enabled]);
}
