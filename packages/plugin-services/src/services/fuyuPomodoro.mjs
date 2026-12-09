import { defineService } from "../define.mjs";

export const fuyuPomodoroV1 = defineService("fuyu.pomodoro/v1", {
  methods: {
    status: true,
    today: true,
  },
  events: {
    changed: true,
  },
});
