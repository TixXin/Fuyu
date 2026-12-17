import type { SlotName } from "@fuyu/plugin-base/protocol";

const EMPTY_PROPS: Readonly<Record<never, never>> = Object.freeze({});

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object";
}

function pickFields(source: unknown, keys: readonly string[]): Record<string, unknown> {
  if (!isRecord(source)) return {};
  const out: Record<string, unknown> = {};
  for (const key of keys) {
    if (source[key] !== undefined) out[key] = source[key];
  }
  return out;
}

export function externalSlotProps(slot: SlotName, props: unknown): unknown {
  switch (slot) {
    case "island.header/v1":
      return isRecord(props) && typeof props.page === "string" ? { page: props.page } : EMPTY_PROPS;
    case "island.collapsed/v1":
      return isRecord(props) && typeof props.paused === "boolean" ? { paused: props.paused } : EMPTY_PROPS;
    case "island.collapsed-center/v1":
      return {
        paused: isRecord(props) ? Boolean(props.paused) : false,
        size: isRecord(props) && typeof props.size === "number" && Number.isFinite(props.size) ? props.size : 0,
      };
    case "island.widget/v1":
      return pickFields(props, ["size", "width", "height", "surface", "visible", "reducedMotion", "powerMode"]);
    case "side-dock.action/v1":
      return pickFields(props, ["size", "strokeWidth", "absoluteStrokeWidth", "className"]);
    case "plugin-window.view/v1":
      return pickFields(props, ["windowId", "kind", "title"]);
    case "island.runner/v1":
      return isRecord(props) && typeof props.quiet === "boolean" ? { quiet: props.quiet } : EMPTY_PROPS;
    case "desktop.widget/v1":
    case "settings.layout/v1":
      return props ?? EMPTY_PROPS;
    case "island.page/v1":
    case "island.alert/v1":
    case "island.notice/v1":
    case "island.line/v1":
    case "island.side/v1":
    case "island.overlay/v1":
    case "island.dev/v1":
    case "settings.category/v1":
    case "settings.section/v1":
    case "settings.runner/v1":
      return EMPTY_PROPS;
  }
}

export function safeExternalCheck<T>(fn: ((context: T) => boolean) | undefined, context: T, fallback = true): boolean {
  if (typeof fn !== "function") return fallback;
  try {
    return Boolean(fn(context));
  } catch {
    return fallback;
  }
}

export function hasSlotComponent(value: unknown): boolean {
  return typeof value === "function" || (typeof value === "object" && value !== null);
}
