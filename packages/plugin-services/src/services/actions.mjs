import { defineService } from "../define.mjs";

export const actionsV1 = defineService("actions/v1", {
  methods: {
    list: true,
    get: true,
    save: true,
    remove: true,
    setEnabled: true,
    setRevoked: true,
    run: { timeoutMs: 75_000 },
    cancel: true,
    secrets: true,
    setSecret: true,
    removeSecret: true,
    listSchedules: true,
    saveSchedule: true,
    removeSchedule: true,
    runSchedule: { timeoutMs: 75_000 },
  },
  events: { changed: true, run: true },
});
