import { AUDIO_ACTIVE_THRESHOLD, AUDIO_SILENCE_HOLD_MS } from "./mediaState.ts";

export interface AudioPeakStoreOptions {
  now?: () => number;
  schedule?: (callback: () => void, ms: number) => () => void;
}

export interface AudioPeakStore {
  get(): number;
  isSilent(): boolean;
  set(next: number): void;
  sample(peak: number, active: boolean): boolean;
  mergeSnapshot(peak: number, active: boolean, paused: boolean): boolean;
  subscribe(listener: () => void): () => void;
}

const defaultSchedule = (callback: () => void, ms: number) => {
  const timer = setTimeout(callback, ms);
  (timer as { unref?: () => void }).unref?.();
  return () => clearTimeout(timer);
};

export function createAudioPeakStore({
  now = () => Date.now(),
  schedule = defaultSchedule,
}: AudioPeakStoreOptions = {}): AudioPeakStore {
  let value = 0;
  let silent = true;
  let wasPaused = true;
  let quietSince: number | null = null;
  let cancelTimer: (() => void) | null = null;
  const listeners = new Set<() => void>();

  const clearSilenceTimer = () => {
    if (!cancelTimer) return;
    cancelTimer();
    cancelTimer = null;
  };

  const update = (nextValue: number, nextSilent: boolean) => {
    const clamped = Number.isFinite(nextValue) && nextValue > 0 ? nextValue : 0;
    if (Object.is(clamped, value) && nextSilent === silent) return;
    value = clamped;
    silent = nextSilent;
    for (const listener of listeners) listener();
  };

  const armSilenceTimer = (startedAt: number) => {
    clearSilenceTimer();
    const remaining = Math.max(0, AUDIO_SILENCE_HOLD_MS - (now() - startedAt));
    cancelTimer = schedule(() => {
      cancelTimer = null;
      if (quietSince !== startedAt) return;
      if (now() - startedAt >= AUDIO_SILENCE_HOLD_MS) {
        update(0, true);
      }
    }, remaining);
  };

  const set = (next: number) => {
    const clamped = Number.isFinite(next) && next > 0 ? next : 0;
    clearSilenceTimer();
    quietSince = null;
    if (clamped >= AUDIO_ACTIVE_THRESHOLD) {
      wasPaused = false;
      update(clamped, false);
      return;
    }
    wasPaused = true;
    update(0, true);
  };

  const evaluateQuiet = (decayed: number) => {
    const at = now();
    if (wasPaused || quietSince === null) {
      wasPaused = false;
      quietSince = at;
      armSilenceTimer(at);
    }
    if (at - quietSince >= AUDIO_SILENCE_HOLD_MS) {
      clearSilenceTimer();
      update(0, true);
      return false;
    }
    const audioActive = decayed >= AUDIO_ACTIVE_THRESHOLD;
    update(audioActive ? decayed : 0, false);
    return audioActive;
  };

  return {
    get: () => value,
    isSilent: () => silent,
    set,
    sample(peak) {
      const cleanPeak = Number.isFinite(peak) && peak > 0 ? peak : 0;
      if (cleanPeak >= AUDIO_ACTIVE_THRESHOLD) {
        wasPaused = false;
        quietSince = null;
        clearSilenceTimer();
        const nextPeak = Math.max(value * 0.82, cleanPeak);
        update(nextPeak, false);
        return true;
      }
      return evaluateQuiet(value * 0.82);
    },
    mergeSnapshot(peak, _active, paused) {
      if (paused) {
        wasPaused = true;
        quietSince = null;
        clearSilenceTimer();
        update(0, true);
        return false;
      }
      const cleanPeak = Number.isFinite(peak) && peak > 0 ? peak : 0;
      if (cleanPeak >= AUDIO_ACTIVE_THRESHOLD) {
        wasPaused = false;
        quietSince = null;
        clearSilenceTimer();
        const nextPeak = Math.max(value * 0.82, cleanPeak);
        update(nextPeak, false);
        return true;
      }
      return evaluateQuiet(Math.max(value * 0.82, cleanPeak));
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

export const audioPeakStore = createAudioPeakStore();
