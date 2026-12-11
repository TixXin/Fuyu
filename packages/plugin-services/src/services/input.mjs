import { defineService } from "../define.mjs";

export const INPUT_KEYS = Object.freeze([
  ..."abcdefghijklmnopqrstuvwxyz0123456789",
  "enter",
  "tab",
  "space",
  "escape",
  "backspace",
  "delete",
  "up",
  "down",
  "left",
  "right",
  "home",
  "end",
  "pageUp",
  "pageDown",
  ...Array.from({ length: 12 }, (_, index) => `f${index + 1}`),
]);

export const INPUT_MODIFIERS = Object.freeze(["ctrl", "shift", "alt", "meta"]);

export const INPUT_MAX_TEXT = 2000;

export const inputV1 = defineService("input/v1", {
  methods: {
    permissions: {},
    typeText: { timeoutMs: 15_000 },
    keyTap: {},
  },
});
