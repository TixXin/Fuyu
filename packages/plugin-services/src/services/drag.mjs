import { defineService } from "../define.mjs";

export const DRAG_MAX_PATHS = 20;

export const dragV1 = defineService("drag/v1", {
  methods: { permissions: true, start: true },
  events: {},
  timeoutMs: 60_000,
});
