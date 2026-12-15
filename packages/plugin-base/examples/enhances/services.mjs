import { defineService } from "@fuyu/plugin-base/services";

export const focusBaseV1 = defineService("example.focus/v1", {
  methods: {
    summary: true,
    bump: true,
  },
  events: {
    changed: true,
  },
});
