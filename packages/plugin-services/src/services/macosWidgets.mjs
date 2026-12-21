import { defineService } from "../define.mjs";

export const MACOS_WIDGET_DEFAULT_CARD_ID = "default";

export const macosWidgetsV1 = defineService("macos-widgets/v1", {
  methods: {
    setView: {},
    removeView: {},
    clear: {},
  },
  events: {},
});
