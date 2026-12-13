import { defineService } from "../define.mjs";

export const CAPTURE_FORMATS = Object.freeze(["png", "jpeg"]);
export const CAPTURE_MIN_WIDTH = 64;
export const CAPTURE_MAX_WIDTH = 4096;
export const CAPTURE_MAX_RECT_SIDE = 16_384;

export const captureV1 = defineService("capture/v1", {
  methods: { permissions: true, displays: true, targets: true, capture: true },
  events: {},
  timeoutMs: 15_000,
});
