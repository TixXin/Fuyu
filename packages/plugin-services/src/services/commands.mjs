import { hostService, hostValue } from "../hostFallback.mjs";

export const COMMAND_VIEW_TYPES = hostValue("COMMAND_VIEW_TYPES", Object.freeze(["list", "grid", "detail", "form"]));
export const VIEW_TONES = hostValue("VIEW_TONES", Object.freeze(["default", "success", "warning", "danger", "info"]));
export const VIEW_FORM_FIELD_TYPES = hostValue("VIEW_FORM_FIELD_TYPES", Object.freeze(["text", "textarea", "number", "checkbox", "select", "date"]));
export const VIEW_GRID_COLUMNS = hostValue("VIEW_GRID_COLUMNS", Object.freeze([3, 4, 5, 6]));
export const VIEW_GRID_ASPECTS = hostValue("VIEW_GRID_ASPECTS", Object.freeze(["1", "3/2", "2/3", "4/3", "16/9"]));
export const VIEW_RESERVED_SHORTCUTS = hostValue("VIEW_RESERVED_SHORTCUTS", Object.freeze(["mod+k", "escape", "enter", "mod+tab"]));
export const COMMAND_VIEW_ERRORS = hostValue("COMMAND_VIEW_ERRORS", Object.freeze(["not-found", "not-view", "bad-view", "too-deep", "timeout", "failed"]));
export const COMMAND_VIEW_LIMITS = hostValue(
  "COMMAND_VIEW_LIMITS",
  Object.freeze({
    bytes: 1_000_000,
    sections: 20,
    items: 500,
    actions: 10,
    accessories: 3,
    metadata: 30,
    fields: 30,
    markdown: 100_000,
    depth: 8,
    viewTimeoutMs: 10_000,
    actionTimeoutMs: 30_000,
    searchThrottleMs: 300,
  }),
);
export const commandsV1 = hostService("commandsV1", "commands/v1", "0.3.11");
