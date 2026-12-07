import { DEFAULT_SETTINGS, sampleScripts, type TeleprompterSnapshot } from "../src/model.ts";

const NOW = Date.parse("2026-12-07T10:30:00");
const scripts = sampleScripts(true, NOW);

const state: TeleprompterSnapshot = {
  scripts,
  settings: { ...DEFAULT_SETTINGS, showInBar: true, barStyle: "icon" },
  playback: {
    activeId: scripts[0].id,
    playing: false,
    progress: 0.32,
    revision: 1,
  },
  sample: false,
  at: NOW,
};

export default {
  now: NOW,
  host: {
    calls: {
      "teleprompter:get": state,
    },
  },
  shots: [
    { slot: "island.page/v1", file: "page.png" },
    { slot: "island.collapsed/v1", file: "bar.png" },
  ],
};
