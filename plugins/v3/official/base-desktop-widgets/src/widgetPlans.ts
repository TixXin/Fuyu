import {
  BASE_PLUGIN_ID,
  BUILTIN_DESKTOP_WIDGETS_OWNER,
  DESKTOP_CANVAS_MARGIN,
  MAX_DESKTOP_HEIGHT,
  MAX_DESKTOP_PLUGIN_CONFIG_BYTES,
  MAX_DESKTOP_WIDGETS_LAYOUT_BYTES,
  MAX_DESKTOP_WIDGET_CONFIG_BYTES,
  MAX_DESKTOP_WIDTH,
  MAX_WIDGETS_PER_PLUGIN,
  MIN_DESKTOP_HEIGHT,
  MIN_DESKTOP_WIDTH,
  type DesktopWidgetItem,
  type DesktopWidgetRect,
  type DesktopWidgetSize,
  type DesktopWidgetsSettings,
  type HostDisplayRecord,
  type PublicDesktopWidgetInstance,
} from "./types.ts";
import {
  VALID_DESKTOP_WIDGET_SIZES,
  clampDesktopDimension,
  clampDesktopWidgetPosition,
  desktopRectsCollide,
  desktopWidgetDimensions,
  findFreePlacement,
  isPlainObject,
  measureWidgetConfigBytes,
  normalizeWidgetConfig,
  parseDesktopWidgetsSettings,
  serializeDesktopWidgetsSettings,
  starterSizeFor,
  utf8ByteLength,
} from "./model.ts";
import { logicError, ownerPluginOfItem, resolveDisplayByMonitorKey, resolveRequestedDisplay, toPublicInstance } from "./serviceLogic.ts";

const WIDGET_ID_RE = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$/;
const VALID_ANCHORS = new Set(["top-left", "top-right", "bottom-left", "bottom-right", "center"]);
const VALID_CHROMES = new Set(["glass", "frameless"]);

function desiredOriginForAnchor(anchor: string, width: number, height: number, canvasWidth: number, canvasHeight: number) {
  const rightX = Math.max(DESKTOP_CANVAS_MARGIN, canvasWidth - width - 32);
  const bottomY = Math.max(DESKTOP_CANVAS_MARGIN, canvasHeight - height - 32);
  if (anchor === "top-left") return { x: DESKTOP_CANVAS_MARGIN, y: 32 };
  if (anchor === "bottom-left") return { x: DESKTOP_CANVAS_MARGIN, y: bottomY };
  if (anchor === "bottom-right") return { x: rightX, y: bottomY };
  if (anchor === "center") return { x: (canvasWidth - width) / 2, y: (canvasHeight - height) / 2 };
  return { x: rightX, y: 32 };
}

function assertBudgets(
  settings: DesktopWidgetsSettings,
  afterRaw: string,
  knownPluginIds: readonly string[],
  ownedWidgetsByPlugin?: ReadonlyMap<string, ReadonlySet<string>>,
): void {
  const totals = new Map<string, number>();
  for (const item of settings.widgets) {
    if (!item.config) continue;
    const bytes = measureWidgetConfigBytes(item.config);
    if (bytes > MAX_DESKTOP_WIDGET_CONFIG_BYTES) {
      throw logicError("too-large", `widget config exceeds ${MAX_DESKTOP_WIDGET_CONFIG_BYTES} bytes`);
    }
    const owner = ownerPluginOfItem(item, knownPluginIds, ownedWidgetsByPlugin);
    if (owner === BUILTIN_DESKTOP_WIDGETS_OWNER || owner === BASE_PLUGIN_ID) continue;
    const next = (totals.get(owner) ?? 0) + bytes;
    if (next > MAX_DESKTOP_PLUGIN_CONFIG_BYTES) {
      throw logicError("too-large", `plugin "${owner}" widget configs exceed ${MAX_DESKTOP_PLUGIN_CONFIG_BYTES} bytes`);
    }
    totals.set(owner, next);
  }
  const layoutBytes = utf8ByteLength(afterRaw);
  if (layoutBytes > MAX_DESKTOP_WIDGETS_LAYOUT_BYTES) {
    throw logicError("too-large", `desktop widgets layout exceeds ${MAX_DESKTOP_WIDGETS_LAYOUT_BYTES} bytes`);
  }
}

function visibleRectsOnDisplay(
  settings: DesktopWidgetsSettings,
  targetMonitorKey: string | null,
  displays: readonly HostDisplayRecord[],
  exceptId: string | null,
): DesktopWidgetRect[] {
  return settings.widgets
    .filter((item) => {
      if (item.hidden === true || item.id === exceptId) return false;
      const resolved = resolveDisplayByMonitorKey(item.monitorKey, settings.monitorKey, displays);
      return resolved.monitorKey === targetMonitorKey;
    })
    .map((item) => ({ x: item.x, y: item.y, ...desktopWidgetDimensions(item.size, item) }));
}

export function validateAddParams(params: unknown) {
  if (!isPlainObject(params)) throw logicError("bad-params", "add takes an object with widgetId");
  const rawWidget = typeof params.widgetId === "string" ? params.widgetId.trim() : "";
  if (!rawWidget) throw logicError("bad-params", "add requires a non-empty widgetId string");
  if (params.size !== undefined && (typeof params.size !== "string" || !VALID_DESKTOP_WIDGET_SIZES.has(params.size as DesktopWidgetSize))) {
    throw logicError("bad-params", "size must be one of s, m, l, w, xl");
  }
  if (params.display !== undefined && typeof params.display !== "string") {
    throw logicError("bad-params", "display must be a string");
  }
  const anchor = params.anchor === undefined ? "top-right" : String(params.anchor);
  if (!VALID_ANCHORS.has(anchor)) throw logicError("bad-params", "anchor must be top-left, top-right, bottom-left, bottom-right or center");
  const chrome = params.chrome === undefined ? "glass" : String(params.chrome);
  if (!VALID_CHROMES.has(chrome)) throw logicError("bad-params", "chrome must be glass or frameless");
  let position: { x: number; y: number } | undefined;
  if (params.position !== undefined) {
    if (!isPlainObject(params.position) || typeof params.position.x !== "number" || !Number.isFinite(params.position.x) || typeof params.position.y !== "number" || !Number.isFinite(params.position.y)) {
      throw logicError("bad-params", "position must be { x: number, y: number }");
    }
    position = { x: params.position.x, y: params.position.y };
  }
  let dimensions: { width: number; height: number } | undefined;
  if (params.dimensions !== undefined) {
    if (!isPlainObject(params.dimensions) || typeof params.dimensions.width !== "number" || !Number.isFinite(params.dimensions.width) || typeof params.dimensions.height !== "number" || !Number.isFinite(params.dimensions.height)) {
      throw logicError("bad-params", "dimensions must be { width: number, height: number }");
    }
    dimensions = {
      width: clampDesktopDimension(params.dimensions.width, MIN_DESKTOP_WIDTH, MAX_DESKTOP_WIDTH),
      height: clampDesktopDimension(params.dimensions.height, MIN_DESKTOP_HEIGHT, MAX_DESKTOP_HEIGHT),
    };
  }
  if (params.config !== undefined && !isPlainObject(params.config)) {
    throw logicError("bad-params", "config must be a JSON object");
  }
  const normalizedConfig = params.config ? normalizeWidgetConfig(params.config) : undefined;
  if (normalizedConfig && measureWidgetConfigBytes(normalizedConfig) > MAX_DESKTOP_WIDGET_CONFIG_BYTES) {
    throw logicError("too-large", `widget config exceeds ${MAX_DESKTOP_WIDGET_CONFIG_BYTES} bytes`);
  }
  return {
    widgetId: rawWidget,
    validWidgetFormat: WIDGET_ID_RE.test(rawWidget),
    size: params.size as DesktopWidgetSize | undefined,
    display: params.display,
    anchor,
    position,
    dimensions,
    config: normalizedConfig,
    chrome: chrome as "glass" | "frameless",
  };
}

export function planAddWidget(input: {
  raw: string | null | undefined;
  callerPlugin: string;
  defaultSize?: DesktopWidgetSize;
  validated: ReturnType<typeof validateAddParams>;
  displays: readonly HostDisplayRecord[];
  knownPluginIds: readonly string[];
  ownedWidgetsByPlugin?: ReadonlyMap<string, ReadonlySet<string>>;
  maskDisplayId?: (rawDisplayId: string) => string;
}): { ok: true; afterRaw: string; instance: PublicDesktopWidgetInstance } | { ok: false; reason: "limit" | "no-space" } {
  const hasStored = typeof input.raw === "string" && input.raw.trim() !== "";
  const base = hasStored ? parseDesktopWidgetsSettings(input.raw) : { ...parseDesktopWidgetsSettings(null), widgets: [] };
  const ownCount = base.widgets.filter((item) => ownerPluginOfItem(item, input.knownPluginIds, input.ownedWidgetsByPlugin) === input.callerPlugin).length;
  if (ownCount >= MAX_WIDGETS_PER_PLUGIN) return { ok: false, reason: "limit" };

  const target = resolveRequestedDisplay(input.validated.display, base.monitorKey, input.displays, input.maskDisplayId);
  const size = input.validated.size ?? input.defaultSize ?? starterSizeFor(input.validated.widgetId);
  const dims = desktopWidgetDimensions(size, input.validated.dimensions);
  const origin = input.validated.position ?? desiredOriginForAnchor(input.validated.anchor, dims.width, dims.height, target.canvasWidth, target.canvasHeight);
  const siblings = visibleRectsOnDisplay(base, target.monitorKey, input.displays, null);
  const rect = findFreePlacement(origin.x, origin.y, dims.width, dims.height, siblings, target.canvasWidth, target.canvasHeight);
  if (!rect) return { ok: false, reason: "no-space" };

  const taken = new Set(base.widgets.map((item) => item.id));
  let id = input.validated.widgetId;
  if (taken.has(id)) {
    let seq = 2;
    while (taken.has(`${input.validated.widgetId}#${seq}`)) seq += 1;
    id = `${input.validated.widgetId}#${seq}`;
  }
  const item: DesktopWidgetItem = {
    id,
    ...(id !== input.validated.widgetId ? { widgetId: input.validated.widgetId } : {}),
    pluginId: input.callerPlugin,
    size,
    x: rect.x,
    y: rect.y,
    ...(input.validated.dimensions ? { width: dims.width, height: dims.height } : {}),
    ...(target.monitorKey ? { monitorKey: target.monitorKey } : {}),
    ...(input.validated.chrome === "frameless" ? { appearance: { material: "frameless" } } : {}),
    ...(input.validated.config ? { config: input.validated.config } : {}),
  };
  const nextSettings: DesktopWidgetsSettings = { ...base, widgets: [...base.widgets, item] };
  const afterRaw = serializeDesktopWidgetsSettings(nextSettings);
  assertBudgets(nextSettings, afterRaw, input.knownPluginIds, input.ownedWidgetsByPlugin);
  const saved = parseDesktopWidgetsSettings(afterRaw);
  const savedItem = saved.widgets.find((entry) => entry.id === id) ?? item;
  return { ok: true, afterRaw, instance: toPublicInstance(savedItem, saved, input.displays, input.knownPluginIds, input.ownedWidgetsByPlugin) };
}

export function planUpdateWidget(input: {
  raw: string | null | undefined;
  callerPlugin: string;
  hasLayoutPermission: boolean;
  params: unknown;
  displays: readonly HostDisplayRecord[];
  knownPluginIds: readonly string[];
  ownedWidgetsByPlugin?: ReadonlyMap<string, ReadonlySet<string>>;
  maskDisplayId?: (rawDisplayId: string) => string;
}): { ok: true; afterRaw: string; instance: PublicDesktopWidgetInstance } | { ok: false; reason: "not-found" | "locked" | "no-space" } {
  if (!isPlainObject(input.params) || typeof input.params.instanceId !== "string" || !input.params.instanceId.trim()) {
    throw logicError("bad-params", "update requires a non-empty instanceId");
  }
  const instanceId = input.params.instanceId.trim();
  const { bounds, display, config, hidden } = input.params;
  if (bounds !== undefined && !isPlainObject(bounds)) throw logicError("bad-params", "bounds must be an object");
  if (display !== undefined && typeof display !== "string") throw logicError("bad-params", "display must be a string");
  if (config !== undefined && !isPlainObject(config)) throw logicError("bad-params", "config must be a JSON object");
  if (hidden !== undefined && typeof hidden !== "boolean") throw logicError("bad-params", "hidden must be a boolean");
  if (typeof input.raw !== "string" || input.raw.trim() === "") return { ok: false, reason: "not-found" };

  const settings = parseDesktopWidgetsSettings(input.raw);
  const targetItem = settings.widgets.find((item) => item.id === instanceId);
  if (!targetItem) return { ok: false, reason: "not-found" };
  const owner = ownerPluginOfItem(targetItem, input.knownPluginIds, input.ownedWidgetsByPlugin);
  if (owner !== input.callerPlugin && !input.hasLayoutPermission) {
    throw logicError("forbidden", `cannot update desktop widget instance "${instanceId}" owned by ${owner}`);
  }
  const wantsGeometry = bounds !== undefined || display !== undefined;
  if (settings.locked && wantsGeometry) return { ok: false, reason: "locked" };

  let nextItem: DesktopWidgetItem = { ...targetItem };
  if (hidden !== undefined) {
    if (hidden) nextItem.hidden = true;
    else delete nextItem.hidden;
  }
  if (config !== undefined) {
    const normalized = normalizeWidgetConfig(config);
    if (normalized) nextItem.config = normalized;
    else delete nextItem.config;
  }
  if (wantsGeometry) {
    const targetDisplay = display !== undefined
      ? resolveRequestedDisplay(display, settings.monitorKey, input.displays, input.maskDisplayId)
      : resolveDisplayByMonitorKey(nextItem.monitorKey, settings.monitorKey, input.displays);
    const curDims = desktopWidgetDimensions(nextItem.size, nextItem);
    const rawW = bounds && bounds.width !== undefined ? bounds.width : curDims.width;
    const rawH = bounds && bounds.height !== undefined ? bounds.height : curDims.height;
    const rawX = bounds && bounds.x !== undefined ? bounds.x : nextItem.x;
    const rawY = bounds && bounds.y !== undefined ? bounds.y : nextItem.y;
    if (typeof rawW !== "number" || !Number.isFinite(rawW) || typeof rawH !== "number" || !Number.isFinite(rawH) || typeof rawX !== "number" || !Number.isFinite(rawX) || typeof rawY !== "number" || !Number.isFinite(rawY)) {
      throw logicError("bad-params", "bounds fields must be finite numbers");
    }
    const nextW = clampDesktopDimension(rawW, MIN_DESKTOP_WIDTH, MAX_DESKTOP_WIDTH);
    const nextH = clampDesktopDimension(rawH, MIN_DESKTOP_HEIGHT, MAX_DESKTOP_HEIGHT);
    if (nextW + DESKTOP_CANVAS_MARGIN * 2 > targetDisplay.canvasWidth || nextH + DESKTOP_CANVAS_MARGIN * 2 > targetDisplay.canvasHeight) {
      return { ok: false, reason: "no-space" };
    }
    const clampedPos = clampDesktopWidgetPosition(rawX, rawY, nextItem.size, targetDisplay.canvasWidth, targetDisplay.canvasHeight, { width: nextW, height: nextH });
    const nextRect = { x: clampedPos.x, y: clampedPos.y, width: nextW, height: nextH };
    if (nextItem.hidden !== true) {
      const siblings = visibleRectsOnDisplay(settings, targetDisplay.monitorKey, input.displays, instanceId);
      if (siblings.some((other) => desktopRectsCollide(nextRect, other, 0))) return { ok: false, reason: "no-space" };
    }
    nextItem = {
      ...nextItem,
      x: nextRect.x,
      y: nextRect.y,
      ...(bounds && (bounds.width !== undefined || bounds.height !== undefined) ? { width: nextW, height: nextH } : {}),
    };
    if (targetDisplay.monitorKey) nextItem.monitorKey = targetDisplay.monitorKey;
    else delete nextItem.monitorKey;
  }

  const nextSettings: DesktopWidgetsSettings = {
    ...settings,
    widgets: settings.widgets.map((entry) => (entry.id === instanceId ? nextItem : entry)),
  };
  const afterRaw = serializeDesktopWidgetsSettings(nextSettings);
  assertBudgets(nextSettings, afterRaw, input.knownPluginIds, input.ownedWidgetsByPlugin);
  const saved = parseDesktopWidgetsSettings(afterRaw);
  const savedItem = saved.widgets.find((entry) => entry.id === instanceId) ?? nextItem;
  return { ok: true, afterRaw, instance: toPublicInstance(savedItem, saved, input.displays, input.knownPluginIds, input.ownedWidgetsByPlugin) };
}

export function planRemoveWidget(input: {
  raw: string | null | undefined;
  callerPlugin: string;
  hasLayoutPermission: boolean;
  params: unknown;
  knownPluginIds: readonly string[];
  ownedWidgetsByPlugin?: ReadonlyMap<string, ReadonlySet<string>>;
}): { ok: true; afterRaw: string } | { ok: false } {
  if (!isPlainObject(input.params) || typeof input.params.instanceId !== "string" || !input.params.instanceId.trim()) {
    throw logicError("bad-params", "remove requires a non-empty instanceId");
  }
  const instanceId = input.params.instanceId.trim();
  if (typeof input.raw !== "string" || input.raw.trim() === "") return { ok: false };
  const settings = parseDesktopWidgetsSettings(input.raw);
  const targetItem = settings.widgets.find((item) => item.id === instanceId);
  if (!targetItem) return { ok: false };
  const owner = ownerPluginOfItem(targetItem, input.knownPluginIds, input.ownedWidgetsByPlugin);
  if (owner !== input.callerPlugin && !input.hasLayoutPermission) {
    throw logicError("forbidden", `cannot remove desktop widget instance "${instanceId}" owned by ${owner}`);
  }
  const nextSettings: DesktopWidgetsSettings = {
    ...settings,
    widgets: settings.widgets.filter((entry) => entry.id !== instanceId),
  };
  return { ok: true, afterRaw: serializeDesktopWidgetsSettings(nextSettings) };
}
