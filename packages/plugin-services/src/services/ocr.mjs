import { defineService } from "../define.mjs";

export const OCR_MAX_INPUT_BYTES = 20 * 1024 * 1024;

export const ocrV1 = defineService("ocr/v1", {
  methods: { recognize: true, readQr: true },
  events: {},
  timeoutMs: 20_000,
});
