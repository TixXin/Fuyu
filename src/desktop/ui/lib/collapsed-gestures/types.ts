export const COLLAPSED_GESTURE_SLOTS = [
  "doubleClick",
  "middleClick",
  "wheelUp",
  "wheelDown",
] as const;

export type CollapsedGestureSlot = (typeof COLLAPSED_GESTURE_SLOTS)[number];

export const BUILTIN_GESTURE_ACTIONS = [
  "none",
  "toggle-expand",
  "media-play-pause",
  "media-previous",
  "media-next",
  "open-search",
  "screenshot",
  "volume-up",
  "volume-down",
] as const;

export type BuiltinGestureAction = (typeof BUILTIN_GESTURE_ACTIONS)[number];

export type PluginGestureAction = `command:${string}:${string}`;

export type CollapsedGestureBinding = BuiltinGestureAction | PluginGestureAction;

export type CollapsedGestureBindings = Record<CollapsedGestureSlot, CollapsedGestureBinding>;

export const DEFAULT_COLLAPSED_GESTURES: Readonly<CollapsedGestureBindings> = Object.freeze({
  doubleClick: "none",
  middleClick: "none",
  wheelUp: "none",
  wheelDown: "none",
});

const BUILTIN_SET = new Set<string>(BUILTIN_GESTURE_ACTIONS);
const COMMAND_PREFIX = "command:";

export function isBuiltinGestureAction(value: unknown): value is BuiltinGestureAction {
  return typeof value === "string" && BUILTIN_SET.has(value);
}

export function parsePluginGestureAction(value: unknown): { pluginId: string; commandId: string } | null {
  if (typeof value !== "string" || !value.startsWith(COMMAND_PREFIX)) return null;
  const rest = value.slice(COMMAND_PREFIX.length);
  const splitAt = rest.indexOf(":");
  if (splitAt <= 0 || splitAt === rest.length - 1) return null;
  const pluginId = rest.slice(0, splitAt).trim();
  const commandId = rest.slice(splitAt + 1).trim();
  if (!pluginId || !commandId) return null;
  return { pluginId, commandId };
}

export function formatPluginGestureAction(pluginId: string, commandId: string): PluginGestureAction {
  return `command:${pluginId}:${commandId}`;
}

export function normalizeCollapsedGestureBinding(value: unknown): CollapsedGestureBinding {
  if (isBuiltinGestureAction(value)) return value;
  const parsed = parsePluginGestureAction(value);
  if (parsed) return formatPluginGestureAction(parsed.pluginId, parsed.commandId);
  return "none";
}

export function normalizeCollapsedGestureBindings(raw: unknown): CollapsedGestureBindings {
  const source = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  return {
    doubleClick: normalizeCollapsedGestureBinding(source.doubleClick),
    middleClick: normalizeCollapsedGestureBinding(source.middleClick),
    wheelUp: normalizeCollapsedGestureBinding(source.wheelUp),
    wheelDown: normalizeCollapsedGestureBinding(source.wheelDown),
  };
}
