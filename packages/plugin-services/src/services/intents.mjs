import { defineService } from "../define.mjs";

export const SEMANTIC_PAYLOAD_TYPES = Object.freeze([
  "text/plain",
  "text/markdown",
  "url",
  "file",
  "files",
  "image",
  "json",
]);

export const INTENTS_MAX_INLINE_BYTES = 256 * 1024;
export const INTENTS_MAX_PATHS = 64;

export const intentsV1 = defineService("intents/v1", {
  methods: {
    find: true,
    dispatch: { timeoutMs: 30_000 },
    types: true,
  },
  events: {
    changed: true,
  },
});
