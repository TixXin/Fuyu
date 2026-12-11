import { defineService } from "../define.mjs";

export const POINTER_MONITOR_SCOPES = Object.freeze(["region", "global"]);

export const pointerMonitorV1 = defineService("pointer-monitor/v1", {
  methods: {
    permissions: {},
    setRegions: {},
    subscribe: {},
    unsubscribe: {},
  },
  events: {
    regionEnter: {},
    regionLeave: {},
    move: {},
    paused: {},
  },
});
