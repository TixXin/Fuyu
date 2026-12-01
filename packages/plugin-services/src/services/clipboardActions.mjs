import { defineService } from "../define.mjs";

export const clipboardActionsV1 = defineService("clipboard.actions/v1", {
  methods: { actions: true, run: { timeoutMs: 75_000 } },
  events: { changed: true },
});
