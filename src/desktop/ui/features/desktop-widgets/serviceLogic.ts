import { normalizeWidgetConfig } from "./appearance.ts";
import { desktopRectsCollide, findNearestFreeDesktopRect } from "./arrange.ts";
import {
  DESKTOP_CANVAS_MARGIN,
  DESKTOP_CARD_GAP,
  DESKTOP_GRID_STEP,
  MAX_DESKTOP_HEIGHT,
  MAX_DESKTOP_WIDTH,
  MIN_DESKTOP_HEIGHT,
  MIN_DESKTOP_WIDTH,
} from "./constants.ts";
import {
  VALID_DESKTOP_WIDGET_SIZES,
  clampDesktopDimension,
  clampDesktopWidgetPosition,
  desktopWidgetDimensions,
  parseDesktopWidgetsSettings,
  serializeDesktopWidgetsSettings,
  snapToDesktopGrid,
  starterDesktopWidgetSizeFor,
} from "./model.ts";
import {
  MAX_WIDGETS_PER_PLUGIN,
  assertConfigSize,
  assertLayoutSize,
  assertPluginConfigBudgets,
  desiredOriginForAnchor,
  fitsDesktopCanvas,
  isPlainObject,
  logicError,
  ownerPluginOfItem,
  resolveDisplayByMonitorKey,
  resolveRequestedDisplay,
  toPublicInstance,
  type HostDisplayRecord,
  type PublicDesktopWidgetInstance,
} from "./serviceModel.ts";
import type {
  DesktopWidgetItem,
  DesktopWidgetRect,
  DesktopWidgetSize,
  DesktopWidgetsSettings,
} from "./types.ts";

export {
  BUILTIN_DESKTOP_WIDGETS_OWNER,
  BUILTIN_WIDGET_IDS,
  MAX_WIDGETS_PER_PLUGIN,
  assertPluginConfigBudgets,
  diffDesktopWidgetInstances,
  isWidgetOwnedByCaller,
  listPublicInstances,
  logicError,
  ownerPluginOfItem,
  resolveDisplayByMonitorKey,
  resolveRequestedDisplay,
  toPublicDisplays,
  toPublicInstance,
  type HostDisplayRecord,
  type InstanceDiffEvent,
  type PublicDesktopDisplay,
  type PublicDesktopWidgetInstance,
} from "./serviceModel.ts";

const WIDGET_ID_RE = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$/;
const VALID_ANCHORS = new Set(["top-left", "top-right", "bottom-left", "bottom-right", "center"]);
const VALID_CHROMES = new Set(["glass", "frameless"]);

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

function findNonOverlappingPlacement(
  desiredX: number,
  desiredY: number,
  width: number,
  height: number,
  others: readonly DesktopWidgetRect[],
  canvasWidth: number,
  canvasHeight: number,
): DesktopWidgetRect | null {
  if (!fitsDesktopCanvas(width, height, canvasWidth, canvasHeight)) return null;
  const maxX = Math.max(
    DESKTOP_CANVAS_MARGIN,
    Math.floor((canvasWidth - width - DESKTOP_CANVAS_MARGIN) / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP,
  );
  const maxY = Math.max(
    DESKTOP_CANVAS_MARGIN,
    Math.floor((canvasHeight - height - DESKTOP_CANVAS_MARGIN) / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP,
  );
  const startX = Math.max(DESKTOP_CANVAS_MARGIN, Math.min(maxX, snapToDesktopGrid(desiredX)));
  const startY = Math.max(DESKTOP_CANVAS_MARGIN, Math.min(maxY, snapToDesktopGrid(desiredY)));
  const landing = { x: startX, y: startY, width, height };
  if (!others.some((other) => desktopRectsCollide(landing, other, DESKTOP_CARD_GAP))) return landing;
  const near = findNearestFreeDesktopRect(landing, others, { width: canvasWidth, height: canvasHeight }, DESKTOP_CARD_GAP);
  if (near) return near;
  for (const spacing of [DESKTOP_CARD_GAP, 0]) {
    let best: { rect: DesktopWidgetRect; dist: number } | null = null;
    for (let y = DESKTOP_CANVAS_MARGIN; y <= maxY; y += DESKTOP_GRID_STEP) {
      for (let x = DESKTOP_CANVAS_MARGIN; x <= maxX; x += DESKTOP_GRID_STEP) {
        const candidate = { x, y, width, height };
        if (others.some((other) => desktopRectsCollide(candidate, other, spacing))) continue;
        const dist = (x - startX) ** 2 + (y - startY) ** 2;
        if (!best || dist < best.dist) best = { rect: candidate, dist };
      }
    }
    if (best) return best.rect;
  }
  return null;
}

function nextUniqueInstanceId(existing: readonly DesktopWidgetItem[], widgetId: string): string {
  const taken = new Set(existing.map((item) => item.id));
  if (!taken.has(widgetId)) return widgetId;
  let seq = 2;
  while (taken.has(`${widgetId}#${seq}`)) seq += 1;
  return `${widgetId}#${seq}`;
}

export function validateAddParams(params: unknown): {
  widgetId: string;
  validWidgetFormat: boolean;
  size?: DesktopWidgetSize;
  display?: string;
  anchor: string;
  position?: { x: number; y: number };
  dimensions?: { width: number; height: number };
  config?: Record<string, unknown>;
  chrome: "glass" | "frameless";
} {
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
  assertConfigSize(normalizedConfig);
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
}):
  | { ok: true; afterRaw: string; instance: PublicDesktopWidgetInstance }
  | { ok: false; reason: "limit" | "no-space" } {
  const hasStored = typeof input.raw === "string" && input.raw.trim() !== "";
  const base = hasStored
    ? parseDesktopWidgetsSettings(input.raw)
    : { ...parseDesktopWidgetsSettings(null), widgets: [] };
  const ownCount = base.widgets.filter(
    (item) => ownerPluginOfItem(item, input.knownPluginIds, input.ownedWidgetsByPlugin) === input.callerPlugin,
  ).length;
  if (ownCount >= MAX_WIDGETS_PER_PLUGIN) return { ok: false, reason: "limit" };

  const target = resolveRequestedDisplay(input.validated.display, base.monitorKey, input.displays, input.maskDisplayId);
  const size = input.validated.size ?? input.defaultSize ?? starterDesktopWidgetSizeFor(input.validated.widgetId);
  const dims = desktopWidgetDimensions(size, input.validated.dimensions);
  const origin = input.validated.position ?? desiredOriginForAnchor(input.validated.anchor, dims.width, dims.height, target.canvasWidth, target.canvasHeight);
  const siblings = visibleRectsOnDisplay(base, target.monitorKey, input.displays, null);
  const rect = findNonOverlappingPlacement(origin.x, origin.y, dims.width, dims.height, siblings, target.canvasWidth, target.canvasHeight);
  if (!rect) return { ok: false, reason: "no-space" };

  const id = nextUniqueInstanceId(base.widgets, input.validated.widgetId);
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
  const nextSettings: DesktopWidgetsSettings = {
    ...base,
    widgets: [...base.widgets, item],
  };
  assertPluginConfigBudgets(nextSettings, input.knownPluginIds, input.ownedWidgetsByPlugin);
  const afterRaw = serializeDesktopWidgetsSettings(nextSettings);
  assertLayoutSize(afterRaw);
  const saved = parseDesktopWidgetsSettings(afterRaw);
  assertPluginConfigBudgets(saved, input.knownPluginIds, input.ownedWidgetsByPlugin);
  const savedItem = saved.widgets.find((entry) => entry.id === id) ?? item;
  return {
    ok: true,
    afterRaw,
    instance: toPublicInstance(savedItem, saved, input.displays, input.knownPluginIds, input.ownedWidgetsByPlugin),
  };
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
}):
  | { ok: true; afterRaw: string; instance: PublicDesktopWidgetInstance }
  | { ok: false; reason: "not-found" | "locked" | "no-space" } {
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
    assertConfigSize(normalized);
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
    if (!fitsDesktopCanvas(nextW, nextH, targetDisplay.canvasWidth, targetDisplay.canvasHeight)) {
      return { ok: false, reason: "no-space" };
    }
    const clampedPos = clampDesktopWidgetPosition(rawX, rawY, nextItem.size, targetDisplay.canvasWidth, targetDisplay.canvasHeight, { width: nextW, height: nextH });
    const nextRect = { x: clampedPos.x, y: clampedPos.y, width: nextW, height: nextH };
    if (nextItem.hidden !== true) {
      const siblings = visibleRectsOnDisplay(settings, targetDisplay.monitorKey, input.displays, instanceId);
      if (siblings.some((other) => desktopRectsCollide(nextRect, other, 0))) {
        return { ok: false, reason: "no-space" };
      }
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
  assertPluginConfigBudgets(nextSettings, input.knownPluginIds, input.ownedWidgetsByPlugin);
  const afterRaw = serializeDesktopWidgetsSettings(nextSettings);
  assertLayoutSize(afterRaw);
  const saved = parseDesktopWidgetsSettings(afterRaw);
  assertPluginConfigBudgets(saved, input.knownPluginIds, input.ownedWidgetsByPlugin);
  const savedItem = saved.widgets.find((entry) => entry.id === instanceId) ?? nextItem;
  return {
    ok: true,
    afterRaw,
    instance: toPublicInstance(savedItem, saved, input.displays, input.knownPluginIds, input.ownedWidgetsByPlugin),
  };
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
