import { defineService } from "../define.mjs";

export const SYSTEM_CONTROL_SCOPES = Object.freeze(["audio", "display", "power", "apps"]);

export const SYSTEM_CONTROL_WRITE_METHODS = Object.freeze([
  "setVolume",
  "setMuted",
  "setAudioOutput",
  "setBrightness",
  "setKeepAwake",
  "launchApp",
  "trimMemoryApps",
]);

export const systemControlV1 = defineService("system-control/v1", {
  methods: {
    permissions: {},
    snapshot: {},
    levels: {},
    audioOutputs: {},
    stats: {},
    topMemoryApps: {},
    keepAwakeStatus: {},
    setVolume: {},
    setMuted: {},
    setAudioOutput: {},
    setBrightness: {},
    setKeepAwake: {},
    launchApp: {},
    trimMemoryApps: { timeoutMs: 60_000 },
  },
  events: {
    changed: {},
  },
});
