import { defineService } from "../define.mjs";

export const aiV1 = defineService("ai/v1", {
  methods: { ask: { timeoutMs: 300_000, progress: true }, status: true },
});
