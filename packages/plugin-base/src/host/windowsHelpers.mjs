import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { entryOf } from "./owner.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources.mjs";

export const WINDOW_RULES_FILE = "window-rules.json";
export const MAX_WINDOWS_PER_PLUGIN = 8;
export const MAX_WINDOWS_TOTAL = 24;
export const MIN_WINDOW_OPACITY = 0.15;
export const MAX_WINDOW_OPACITY = 1.0;
export const MAX_INTERACTIVE_RECTS = 64;
export const ABOVE_FULLSCREEN_PERMISSION = "windows:above-fullscreen";

export const DEFAULT_RULES = Object.freeze({
  disallowAlwaysOnTop: false,
  disallowClickThrough: false,
  hideAll: false,
});

export function readRulesFile(file) {
  try {
    const parsed = JSON.parse(readFileSync(file, "utf8"));
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const clean = {};
    for (const [id, raw] of Object.entries(parsed)) {
      if (!raw || typeof raw !== "object" || Array.isArray(raw)) continue;
      clean[id] = {
        disallowAlwaysOnTop: raw.disallowAlwaysOnTop === true,
        disallowClickThrough: raw.disallowClickThrough === true,
        hideAll: raw.hideAll === true,
      };
    }
    return clean;
  } catch {
    return {};
  }
}

export function writeRulesFile(file, rules) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, `${JSON.stringify(rules, null, 2)}\n`);
}

export function normalizeLayer(value, fallback = "normal") {
  if (value === undefined) return fallback;
  if (value === "normal" || value === "desktop") return value;
  throw serviceError("bad-params", 'window layer must be "normal" or "desktop"');
}

export function normalizeOwnerWidgetInstanceId(value) {
  if (value === undefined || value === null) return null;
  if (typeof value !== "string" || value.trim() === "") {
    throw serviceError("bad-params", "ownerWidgetInstanceId must be a non-empty string");
  }
  return value.trim();
}

export function normalizeOpacity(value, fallback = MAX_WINDOW_OPACITY) {
  if (value === undefined) return fallback;
  if (typeof value !== "number" || !Number.isFinite(value) || value < MIN_WINDOW_OPACITY || value > MAX_WINDOW_OPACITY) {
    throw serviceError("bad-params", `window opacity must be a finite number between ${MIN_WINDOW_OPACITY} and ${MAX_WINDOW_OPACITY}`);
  }
  return value;
}

export function normalizeDisplayId(value, fallback = null) {
  if (value === undefined) return fallback;
  if (value === null) return null;
  if (typeof value !== "string" || value.trim() === "") {
    throw serviceError("bad-params", "window displayId must be a non-empty string");
  }
  return value.trim();
}

export function normalizeAnchor(value, fallback = null) {
  if (value === undefined) return fallback;
  if (value === null) return null;
  if (value === "cursor") return "cursor";
  throw serviceError("bad-params", 'window anchor must be "cursor"');
}

export function normalizeInteractiveRects(value, fallback = null) {
  if (value === undefined) return fallback;
  if (value === null) return null;
  if (!Array.isArray(value)) {
    throw serviceError("bad-params", "interactiveRects must be a list of { x, y, width, height }");
  }
  if (value.length === 0) return null;
  if (value.length > MAX_INTERACTIVE_RECTS) {
    throw serviceError("bad-params", `interactiveRects can have at most ${MAX_INTERACTIVE_RECTS} rectangles`);
  }
  return value.map((rect, index) => {
    if (!rect || typeof rect !== "object" || Array.isArray(rect)) {
      throw serviceError("bad-params", `interactiveRects[${index}] must be an object`);
    }
    const { x, y, width, height } = rect;
    if (
      typeof x !== "number" || !Number.isFinite(x) ||
      typeof y !== "number" || !Number.isFinite(y) ||
      typeof width !== "number" || !Number.isFinite(width) || width <= 0 ||
      typeof height !== "number" || !Number.isFinite(height) || height <= 0
    ) {
      throw serviceError("bad-params", `interactiveRects[${index}] needs finite x, y and positive width, height`);
    }
    return { x, y, width, height };
  });
}

export function hasWindowPermission(ctx, permission) {
  const entry = entryOf(ctx);
  if (!entry) return true;
  const meta = entry.options?.[SOURCE];
  if (!meta) return true;
  const declared = Array.isArray(meta.declared?.permissions)
    ? meta.declared.permissions
    : Array.isArray(meta.permissions)
      ? meta.permissions
      : Array.isArray(entry.options?.permissions)
        ? entry.options.permissions
        : [];
  return declared.includes(permission);
}

export function requireAboveFullscreenPermission(ctx) {
  if (!hasWindowPermission(ctx, ABOVE_FULLSCREEN_PERMISSION)) {
    throw serviceError(
      "permission-undeclared",
      `aboveFullscreen requires "${ABOVE_FULLSCREEN_PERMISSION}" in fuyu.permissions`,
      { permission: ABOVE_FULLSCREEN_PERMISSION },
    );
  }
}

export function applyGuardrails(desired, rules) {
  const aboveFullscreen = desired.layer === "desktop" || rules.disallowAlwaysOnTop ? false : Boolean(desired.aboveFullscreen);
  const alwaysOnTop = desired.layer === "desktop" || rules.disallowAlwaysOnTop ? false : Boolean(desired.alwaysOnTop || aboveFullscreen);
  const interactiveRects =
    rules.disallowClickThrough || !Array.isArray(desired.interactiveRects)
      ? null
      : desired.interactiveRects.map((rect) => ({ ...rect }));
  return {
    ...desired,
    alwaysOnTop,
    aboveFullscreen,
    nonActivating: desired.layer === "desktop" ? true : Boolean(desired.nonActivating),
    frameless: Boolean(desired.frameless),
    contentProtected: Boolean(desired.contentProtected),
    opacity: typeof desired.opacity === "number" ? desired.opacity : MAX_WINDOW_OPACITY,
    displayId: desired.displayId ?? null,
    anchor: desired.anchor ?? null,
    interactiveRects,
    clickThrough: rules.disallowClickThrough ? false : Boolean(desired.clickThrough),
    visible: rules.hideAll ? false : Boolean(desired.visible),
    focusable: desired.layer === "desktop" ? false : desired.focusable !== false,
  };
}

export function buildOpenRpcSpec(owner, id, state, revision = null) {
  return {
    pluginId: owner,
    windowId: id,
    title: state.title,
    kind: state.kind,
    layer: state.layer,
    width: state.width,
    height: state.height,
    x: state.x,
    y: state.y,
    alwaysOnTop: state.alwaysOnTop,
    aboveFullscreen: state.aboveFullscreen,
    nonActivating: state.nonActivating,
    frameless: state.frameless,
    contentProtected: state.contentProtected,
    opacity: state.opacity,
    ...(state.displayId ? { displayId: state.displayId } : {}),
    ...(state.anchor ? { anchor: state.anchor } : {}),
    ...(state.interactiveRects ? { interactiveRects: state.interactiveRects } : {}),
    clickThrough: state.clickThrough,
    resizable: state.resizable,
    visible: state.visible,
    focusable: state.focusable,
    ...(state.ownerWidgetInstanceId ? { ownerWidgetInstanceId: state.ownerWidgetInstanceId } : {}),
    ...(revision ? { revision } : {}),
  };
}

export function buildUpdateRpcPatch(patch, state) {
  return {
    ...(typeof patch?.title === "string" ? { title: state.title } : {}),
    ...(patch?.layer !== undefined ? { layer: state.layer } : {}),
    ...(typeof patch?.width === "number" ? { width: state.width } : {}),
    ...(typeof patch?.height === "number" ? { height: state.height } : {}),
    ...(patch?.x === null || typeof patch?.x === "number" ? { x: state.x } : {}),
    ...(patch?.y === null || typeof patch?.y === "number" ? { y: state.y } : {}),
    ...(typeof patch?.alwaysOnTop === "boolean" || typeof patch?.aboveFullscreen === "boolean" || patch?.layer !== undefined
      ? { alwaysOnTop: state.alwaysOnTop }
      : {}),
    ...(typeof patch?.aboveFullscreen === "boolean" || patch?.layer !== undefined ? { aboveFullscreen: state.aboveFullscreen } : {}),
    ...(typeof patch?.nonActivating === "boolean" || patch?.layer !== undefined ? { nonActivating: state.nonActivating } : {}),
    ...(typeof patch?.frameless === "boolean" ? { frameless: state.frameless } : {}),
    ...(typeof patch?.contentProtected === "boolean" ? { contentProtected: state.contentProtected } : {}),
    ...(patch?.opacity !== undefined ? { opacity: state.opacity } : {}),
    ...(patch?.displayId !== undefined ? { displayId: state.displayId } : {}),
    ...(patch?.anchor !== undefined ? { anchor: state.anchor } : {}),
    ...(patch?.interactiveRects !== undefined ? { interactiveRects: state.interactiveRects ?? [] } : {}),
    ...(typeof patch?.clickThrough === "boolean" ? { clickThrough: state.clickThrough } : {}),
    ...(typeof patch?.resizable === "boolean" ? { resizable: state.resizable } : {}),
    ...(typeof patch?.visible === "boolean" ? { visible: state.visible } : {}),
    ...(typeof patch?.focusable === "boolean" || patch?.layer !== undefined ? { focusable: state.focusable } : {}),
  };
}

export function syncSuppressed(record, rpcInfo) {
  const next = Boolean(rpcInfo?.suppressed === true && record.state.layer === "desktop" && record.state.visible);
  if (next) record.state.suppressed = true;
  else delete record.state.suppressed;
  return next;
}

export function dropRecord(windows, owner, id) {
  const bucket = windows.get(owner);
  const record = bucket?.get(id) ?? null;
  if (record) bucket.delete(id);
  if (bucket?.size === 0) windows.delete(owner);
  return record;
}

export function followUser(record, event) {
  let changed = false;
  if (event.type === "moved" && Number.isFinite(event.x) && Number.isFinite(event.y)) {
    record.desired.x = record.state.x = event.x;
    record.desired.y = record.state.y = event.y;
  }
  if (event.type === "resized" && event.width > 0 && event.height > 0) {
    record.desired.width = record.state.width = event.width;
    record.desired.height = record.state.height = event.height;
  }
  if (event.type === "suppressed" && typeof event.suppressed === "boolean") {
    const prev = record.state.suppressed === true;
    const next = syncSuppressed(record, { suppressed: event.suppressed });
    changed = prev !== next;
  }
  return changed;
}
