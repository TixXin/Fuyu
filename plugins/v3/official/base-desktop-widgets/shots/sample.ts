import type { BaseWidgetsViewState } from "../src/types.ts";

const NOW = Date.parse("2026-12-20T10:24:00");

const sampleState: BaseWidgetsViewState = {
  supported: true,
  open: true,
  visible: true,
  settings: {
    enabled: true,
    monitorKey: "0,0:2560x1440",
    locked: false,
    opacity: 84,
    widgets: [
      { id: "todos", size: "m", x: 2208, y: 32 },
      { id: "weather", pluginId: "@fuyu/weather", size: "m", x: 2208, y: 224 },
      { id: "system-status", size: "s", x: 2320, y: 416 },
    ],
  },
  displays: [
    {
      id: "0:2560x1440@0,0",
      monitorKey: "0,0:2560x1440",
      name: "Studio Display",
      primary: true,
      bounds: { x: 0, y: 0, width: 2560, height: 1440 },
      workArea: { x: 0, y: 28, width: 2560, height: 1412 },
      scaleFactor: 2,
      logicalWorkWidth: 2560,
      logicalWorkHeight: 1412,
    },
  ],
  externalWidgets: [
    { id: "weather", pluginId: "@fuyu/weather", name: "天气", defaultSize: "m" },
  ],
  presets: [
    { id: "preset-work", name: "工作桌面", widgets: 3 },
  ],
};

export default {
  now: NOW,
  host: {
    calls: {
      getState: sampleState,
    },
  },
  shots: [
    { slot: "settings.section/v1", file: "settings.png" },
  ],
};
