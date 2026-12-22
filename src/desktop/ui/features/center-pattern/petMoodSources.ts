import { appearanceV1, mediaV1, timersV1, type MascotMoodEntry, type Timer } from "@fuyu/plugin-services";
import type { windowServices } from "../plugin-kernel/services";

type PetServices = Pick<typeof windowServices, "get" | "has" | "watch">;

type PetSourceHandlers = {
  moods: (entries: readonly MascotMoodEntry[]) => void;
  musicPlaying: (playing: boolean) => void;
  timerRunning: (running: boolean) => void;
};

const isRunning = (state: { timers?: readonly Timer[] } | null | undefined) =>
  Array.isArray(state?.timers) && state.timers.some((timer) => timer.runningSince !== null && !timer.hidden);

export function watchPetSources(services: PetServices, on: PetSourceHandlers): () => void {
  let cancelled = false;
  const appearance = services.get(appearanceV1);
  const media = services.get(mediaV1);
  const timers = services.get(timersV1);

  const ask = <T,>(name: string, query: () => Promise<T>, apply: (answer: T) => void, reset: () => void) => {
    if (!services.has(name)) {
      reset();
      return;
    }
    void query().then((answer) => {
      if (!cancelled && services.has(name)) apply(answer);
    }, () => undefined);
  };

  const sync = () => {
    ask(appearanceV1.name, () => appearance.moods(), (entries) => Array.isArray(entries) && on.moods(entries), () => on.moods([]));
    ask(mediaV1.name, () => media.nowPlaying({ includeCover: false }), (playing) => on.musicPlaying(Boolean(playing?.playing)), () => on.musicPlaying(false));
    ask(timersV1.name, () => timers.list(), (state) => on.timerRunning(isRunning(state)), () => on.timerRunning(false));
  };

  const stops: Array<() => unknown> = [
    appearance.on("moodChanged", (payload) => {
      if (!cancelled && Array.isArray(payload?.entries)) on.moods(payload.entries);
    }),
    media.on("changed", (playing) => {
      if (!cancelled) on.musicPlaying(Boolean(playing?.playing));
    }),
    timers.on("changed", (state) => {
      if (!cancelled) on.timerRunning(isRunning(state));
    }),
  ];
  sync();
  stops.push(services.watch(sync));
  return () => {
    cancelled = true;
    for (const stop of stops) void stop();
  };
}
