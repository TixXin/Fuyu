import { defineService } from "../define.mjs";

export const fuyuWorldClockV1 = defineService("fuyu.world-clock/v1", {
  methods: {
    cities: true,
    focused: true,
  },
  events: {
    changed: true,
  },
});
