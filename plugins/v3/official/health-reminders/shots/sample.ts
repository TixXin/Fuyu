import { DEFAULT_SETTINGS, dateKey, type HealthSnapshot } from "../src/model.ts";

const NOW = Date.parse("2026-12-07T15:30:00");

const sampleSnapshot: HealthSnapshot = {
  at: NOW,
  idleAvailable: true,
  settings: {
    ...DEFAULT_SETTINGS,
    showInBar: true,
    barMetric: "water",
  },
  state: {
    date: dateKey(NOW),
    sedentary: {
      elapsedMs: 28 * 60_000,
      dueAt: null,
      snoozedUntil: null,
      notifiedAt: null,
    },
    water: {
      elapsedMs: 36 * 60_000,
      dueAt: null,
      snoozedUntil: null,
      notifiedAt: null,
      cupsToday: 5,
    },
    eyeCare: {
      elapsedMs: 20 * 60_000,
      dueAt: NOW,
      snoozedUntil: null,
      notifiedAt: NOW,
      restingUntil: null,
    },
    standsToday: 3,
    eyeRestsToday: 6,
    manualPaused: false,
    quiet: false,
    locked: false,
    away: false,
    lastTickAt: NOW,
  },
};

export default {
  now: NOW,
  host: {
    calls: {
      snapshot: sampleSnapshot,
      reportQuiet: sampleSnapshot,
    },
  },
  shots: [
    { slot: "island.page/v1", file: "page.png" },
    { slot: "island.collapsed/v1", file: "bar.png" },
  ],
};
