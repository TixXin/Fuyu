import { defineService } from "../define.mjs";

export const fuyuCountdownV1 = defineService("fuyu.countdown/v1", {
  methods: {
    list: true,
    primary: true,
  },
  events: {
    changed: true,
  },
});
