import { defineService } from "../define.mjs";

export const SELECTION_SOURCES = Object.freeze(["accessibility", "clipboard"]);
export const SELECTION_MAX_LENGTH = 100_000;

export const selectionV1 = defineService("selection/v1", {
  methods: {
    permissions: {},
    get: { timeoutMs: 5_000 },
  },
  events: {},
});
