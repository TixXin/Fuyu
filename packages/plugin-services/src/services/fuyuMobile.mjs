import { defineService } from "../define.mjs";

export const MOBILE_CARD_KINDS = Object.freeze(["status", "list", "controls"]);

export const fuyuMobileV1 = defineService("fuyu.mobile/v1", {
  methods: {
    register: {},
    unregister: {},
    respond: {},
    publish: {},
  },
  events: {
    call: {},
  },
});
