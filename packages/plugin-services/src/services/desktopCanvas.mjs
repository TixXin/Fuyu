import { defineService } from "../define.mjs";

export const DESKTOP_CANVAS_MEDIA_MODES = Object.freeze(["file", "folder"]);

export const desktopCanvasV1 = defineService("desktop.canvas/v1", {
  methods: {
    displays: true,
    state: true,
    syncOwnedWidgets: true,
    grantStatus: true,
    ensureAddGrant: { timeoutMs: 65_000 },
    pickMedia: { timeoutMs: 120_000 },
    listMedia: true,
    removeMedia: true,
  },
  events: {
    grantDecision: true,
  },
});
