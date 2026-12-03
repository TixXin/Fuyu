import type { SampleDemo, ShotsSample } from "@fuyu/plugin-cli";
import { COUNTDOWN_MS, METHODS, TOPICS, isTicking, type TimerList } from "../src/timers.ts";
import type { Timer } from "@fuyu/plugin-services";

const NOW = Date.parse("2026-12-03T09:40:00");

let timers: Timer[] = [
  { id: "focus", kind: "countdown", durationMs: COUNTDOWN_MS, elapsedMs: 0, runningSince: NOW - 7 * 60_000 - 12_000, alerted: false },
  { id: "tea", kind: "countdown", durationMs: 4 * 60_000, elapsedMs: 4 * 60_000, runningSince: null, alerted: true },
  { id: "run", kind: "stopwatch", durationMs: 0, elapsedMs: 31 * 60_000 + 5_000, runningSince: null, alerted: false },
];

const list = (): TimerList => ({ timers, at: Date.now() });

export default {
  now: NOW,
  host: {
    calls: {
      [METHODS.list]: list,
      [METHODS.start]: (_params: unknown, demo: SampleDemo) => {
        const timer: Timer = { id: `sample-${timers.length}`, kind: "countdown", durationMs: COUNTDOWN_MS, elapsedMs: 0, runningSince: Date.now(), alerted: false };
        timers = [timer, ...timers];
        demo.publish(TOPICS.timers, list());
        return { timer };
      },
      [METHODS.dismiss]: (_params: unknown, demo: SampleDemo) => {
        const before = timers.length;
        timers = timers.filter((timer) => !timer.alerted);
        demo.publish(TOPICS.timers, list());
        return { removed: before - timers.length };
      },
    },
  },
  live(demo: SampleDemo) {
    demo.every(1000, () => {
      if (timers.some((timer) => isTicking(timer, Date.now()))) demo.publish(TOPICS.timers, list());
    });
  },
} satisfies ShotsSample;
