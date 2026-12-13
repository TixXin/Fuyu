import { defineService } from "../define.mjs";

export const SOUND_EVENTS = Object.freeze([
  "start",
  "complete",
  "error",
  "approval",
  "question",
  "ack",
  "compact",
  "idle",
  "quotaLow",
  "quotaReset",
  "notify",
  "warning",
]);

export const SOUND_MIN_INTERVAL_MS = 300;

export const soundV1 = defineService("sound/v1", {
  methods: {
    play: true,
    packs: true,
    events: true,
    setPolicy: true,
    reportPacks: true,
  },
  events: {
    changed: true,
    playRequested: true,
  },
});
