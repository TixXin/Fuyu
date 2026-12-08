import { defineService } from "../define.mjs";

export const fuyuWeatherV1 = defineService("fuyu.weather/v1", {
  methods: {
    current: true,
    forecast: true,
    location: true,
  },
  events: {
    changed: true,
  },
});
