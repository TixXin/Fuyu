import { defineService } from "../define.mjs";

export const textActionsV1 = defineService("text-actions/v1", {
  methods: { open: true, actions: true, run: { timeoutMs: 30_000 } },
  events: { open: true },
});
