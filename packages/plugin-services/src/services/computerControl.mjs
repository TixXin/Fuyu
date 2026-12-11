import { defineService } from "../define.mjs";

export const COMPUTER_CONTROL_ACTIONS = Object.freeze(["press", "setValue", "focus", "pasteText", "keyCombo"]);

export const COMPUTER_CONTROL_ERROR_CODES = Object.freeze(["STALE_REF", "SCREEN_LOCKED", "RESTRICTED_APP", "NO_PERMISSION", "RATE_LIMITED", "WINDOW_GONE", "UNSUPPORTED", "FAILED"]);

export const computerControlV1 = defineService("computer-control/v1", {
  methods: {
    permissions: {},
    listWindows: {},
    snapshot: { timeoutMs: 15_000 },
    act: { timeoutMs: 15_000 },
    captureWindow: { timeoutMs: 15_000 },
    stop: {},
  },
});
