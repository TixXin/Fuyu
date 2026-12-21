import { isPlainObject } from "./protocol.mjs";

export const VIEW_SURFACES = Object.freeze([
  "command-palette",
  "tray",
  "mobile",
  "island-gpui",
  "desktop-card",
  "macos-widget",
]);

export const MACOS_WIDGET_SIZES = Object.freeze(["small", "medium", "large"]);

export const MACOS_WIDGET_LIST_LIMITS = Object.freeze({
  small: 3,
  medium: 4,
  large: 10,
  s: 3,
  m: 4,
  l: 10,
});

export function resolveMacosWidgetListLimit(size = "large") {
  if (typeof size === "string" && Object.hasOwn(MACOS_WIDGET_LIST_LIMITS, size)) {
    return MACOS_WIDGET_LIST_LIMITS[size];
  }
  throw new Error(`unknown macos-widget size "${String(size)}"; expected one of ${MACOS_WIDGET_SIZES.join(", ")}`);
}

export const SURFACE_CAPABILITIES = Object.freeze({
  "command-palette": Object.freeze({
    id: "command-palette",
    blocks: Object.freeze(["metric", "list", "grid", "detail", "form", "controls", "stack"]),
    maxListItems: 500,
    maxSections: 20,
    maxControls: 12,
    maxActionsPerItem: 10,
    maxStackDepth: 4,
    controlKinds: Object.freeze(["button", "toggle", "slider"]),
    dispatchKinds: Object.freeze(["command", "callback", "copy", "openUrl", "intent"]),
    supportsConfirm: true,
    supportsShortcut: true,
    supportsSearchBar: true,
    supportsDetailPane: true,
    supportsMarkdown: true,
    supportsStaleAfterMs: true,
    supportsSafetyLevels: false,
    supportsRichIcons: true,
    supportsTimeline: false,
  }),
  tray: Object.freeze({
    id: "tray",
    blocks: Object.freeze(["metric", "list", "controls"]),
    maxListItems: 5,
    maxSections: 1,
    maxControls: 4,
    maxActionsPerItem: 1,
    maxStackDepth: 0,
    controlKinds: Object.freeze(["button"]),
    dispatchKinds: Object.freeze(["command", "copy", "openUrl"]),
    supportsConfirm: false,
    supportsShortcut: false,
    supportsSearchBar: false,
    supportsDetailPane: false,
    supportsMarkdown: false,
    supportsStaleAfterMs: false,
    supportsSafetyLevels: false,
    supportsRichIcons: false,
    supportsTimeline: false,
  }),
  mobile: Object.freeze({
    id: "mobile",
    blocks: Object.freeze(["metric", "list", "controls"]),
    maxListItems: 50,
    maxSections: 1,
    maxControls: 12,
    maxActionsPerItem: 1,
    maxStackDepth: 0,
    controlKinds: Object.freeze(["button", "toggle", "slider"]),
    dispatchKinds: Object.freeze(["command", "callback", "openUrl"]),
    supportsConfirm: true,
    supportsShortcut: false,
    supportsSearchBar: false,
    supportsDetailPane: false,
    supportsMarkdown: false,
    supportsStaleAfterMs: true,
    supportsSafetyLevels: true,
    supportsRichIcons: false,
    supportsTimeline: false,
  }),
  "island-gpui": Object.freeze({
    id: "island-gpui",
    blocks: Object.freeze(["metric", "list", "grid", "detail", "form", "controls", "stack"]),
    maxListItems: 200,
    maxSections: 20,
    maxControls: 12,
    maxActionsPerItem: 8,
    maxStackDepth: 4,
    controlKinds: Object.freeze(["button", "toggle", "slider"]),
    dispatchKinds: Object.freeze(["command", "callback", "copy", "openUrl", "intent"]),
    supportsConfirm: true,
    supportsShortcut: true,
    supportsSearchBar: true,
    supportsDetailPane: true,
    supportsMarkdown: true,
    supportsStaleAfterMs: true,
    supportsSafetyLevels: false,
    supportsRichIcons: true,
    supportsTimeline: false,
  }),
  "desktop-card": Object.freeze({
    id: "desktop-card",
    blocks: Object.freeze(["metric", "list", "controls", "stack"]),
    maxListItems: 12,
    maxSections: 4,
    maxControls: 6,
    maxActionsPerItem: 2,
    maxStackDepth: 2,
    controlKinds: Object.freeze(["button", "toggle"]),
    dispatchKinds: Object.freeze(["command", "callback", "copy", "openUrl"]),
    supportsConfirm: true,
    supportsShortcut: false,
    supportsSearchBar: false,
    supportsDetailPane: false,
    supportsMarkdown: false,
    supportsStaleAfterMs: true,
    supportsSafetyLevels: false,
    supportsRichIcons: true,
    supportsTimeline: false,
  }),
  "macos-widget": Object.freeze({
    id: "macos-widget",
    blocks: Object.freeze(["metric", "list", "controls", "stack"]),
    maxListItems: 10,
    listLimits: Object.freeze({ small: 3, medium: 4, large: 10 }),
    maxSections: 2,
    maxControls: 4,
    maxActionsPerItem: 2,
    maxStackDepth: 2,
    controlKinds: Object.freeze(["button", "toggle"]),
    dispatchKinds: Object.freeze(["command", "openUrl"]),
    supportsConfirm: false,
    supportsShortcut: false,
    supportsSearchBar: false,
    supportsDetailPane: false,
    supportsMarkdown: false,
    supportsStaleAfterMs: true,
    supportsSafetyLevels: false,
    supportsRichIcons: true,
    supportsTimeline: true,
  }),
});

export function getSurfaceCapabilities(surface) {
  if (typeof surface === "string") {
    const profile = SURFACE_CAPABILITIES[surface];
    if (!profile) {
      throw new Error(`unknown surface "${surface}"; expected one of ${VIEW_SURFACES.join(", ")}`);
    }
    return profile;
  }
  if (isPlainObject(surface) && Array.isArray(surface.blocks)) {
    return surface;
  }
  throw new Error("surface must be a known surface id or a capabilities object");
}
