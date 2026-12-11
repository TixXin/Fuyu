import { defineService } from "../define.mjs";

export const NOTIFICATION_MAX_ACTIONS = 3;

export const notificationsV1 = defineService("notifications/v1", {
  methods: {
    permissions: {},
    show: {},
    close: {},
  },
  events: {
    action: {},
  },
});
