import { defineService } from "../define.mjs";

export const MOBILE_SURFACE_LEVELS = Object.freeze(["read", "write", "control"]);

export const MOBILE_GATEWAY_PLUGIN = "@fuyu/mobile-bridge";

export const mobileGrantsV1 = defineService("mobile-grants/v1", {
  methods: {
    surfaces: {},
    grants: {},
    audit: {},
    authorize: {},
    record: {},
    revoke: {},
  },
  events: {
    changed: {},
  },
});
