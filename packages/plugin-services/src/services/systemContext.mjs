import { defineService } from "../define.mjs";

export const SYSTEM_CONTEXT_EVENTS = Object.freeze(["app", "idle", "lock", "sleep", "power", "network", "displays"]);
export const IDLE_AFTER_SECONDS = 60;

export const systemContextV1 = defineService("system-context/v1", {
  methods: { snapshot: true },
  events: Object.fromEntries(SYSTEM_CONTEXT_EVENTS.map((event) => [event, true])),
});
