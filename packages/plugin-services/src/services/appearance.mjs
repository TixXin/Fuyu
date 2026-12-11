import { defineService } from "../define.mjs";

export const JELLYFISH_STYLES = Object.freeze(["vector", "flat", "sticker", "mono", "neon", "chunky", "fine"]);

export const appearanceV1 = defineService("appearance/v1", {
  methods: { get: true, report: true },
  events: { changed: true },
});
