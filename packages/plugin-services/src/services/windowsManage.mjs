import { defineService } from "../define.mjs";

export const WINDOWS_MANAGE_SCOPES = Object.freeze(["read", "write"]);
export const WINDOWS_MANAGE_WRITE_METHODS = Object.freeze(["focus", "move", "resize", "minimize", "snap"]);
export const SNAP_LAYOUTS = Object.freeze([
  "left-half",
  "right-half",
  "top-half",
  "bottom-half",
  "top-left",
  "top-right",
  "bottom-left",
  "bottom-right",
  "maximize",
  "center",
]);

export const windowsManageV1 = defineService("windows.manage/v1", {
  methods: {
    permissions: {},
    list: {},
    focus: {},
    move: {},
    resize: {},
    minimize: {},
    snap: {},
  },
  events: {},
});
