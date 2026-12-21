import { defineService } from "../define.mjs";

export const SETTINGS_KV_KEYS = Object.freeze(["fuyu-desktop-widgets"]);

export const settingsKvV1 = defineService("settings.kv/v1", {
  methods: {
    keys: true,
    get: true,
    cas: true,
  },
  events: {
    changed: true,
  },
});
