import { defineService } from "../define.mjs";

export const DESKTOP_WIDGETS_MAX_PER_PLUGIN = 8;
export const DESKTOP_WIDGET_SIZES = Object.freeze(["s", "m", "l", "w", "xl"]);
export const DESKTOP_WIDGET_CHROMES = Object.freeze(["glass", "frameless"]);
export const DESKTOP_WIDGET_ANCHORS = Object.freeze(["top-left", "top-right", "bottom-left", "bottom-right", "center"]);
export const DESKTOP_WIDGET_CHANGE_KINDS = Object.freeze(["bounds", "display", "config", "visibility"]);

export const fuyuDesktopWidgetsV1 = defineService("fuyu.desktop-widgets/v1", {
  methods: {
    status: {},
    list: {},
    add: { timeoutMs: 65_000 },
    update: {},
    remove: {},
  },
  events: {
    instanceAdded: {},
    instanceRemoved: {},
    instanceChanged: {},
  },
});
