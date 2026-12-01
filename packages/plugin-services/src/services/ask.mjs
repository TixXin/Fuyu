import { defineService } from "../define.mjs";

export const askV1 = defineService("ask/v1", {
  methods: { open: true },
  events: { open: true },
});
