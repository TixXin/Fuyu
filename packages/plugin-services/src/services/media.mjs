import { defineService } from "../define.mjs";

export const mediaV1 = defineService("media/v1", {
  methods: { nowPlaying: true, sessions: true, playPause: true, next: true, previous: true, seek: true },
  events: { changed: true },
});
