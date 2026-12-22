import type { Json } from "@fuyu/plugin-base";

export const STORAGE_KEY = "fuyu-desktop-widgets";
export const BASE_PLUGIN_ID = "@fuyu/base-desktop-widgets";
export const BUILTIN_DESKTOP_WIDGETS_OWNER = "desktop-widgets";

export const DESKTOP_GRID_STEP = 16;
export const DESKTOP_CANVAS_MARGIN = 16;
export const DESKTOP_CARD_GAP = 16;
export const MIN_DESKTOP_WIDTH = 128;
export const MAX_DESKTOP_WIDTH = 960;
export const MIN_DESKTOP_HEIGHT = 96;
export const MAX_DESKTOP_HEIGHT = 720;
export const MIN_DESKTOP_OPACITY = 0;
export const MAX_DESKTOP_OPACITY = 100;
export const DEFAULT_DESKTOP_OPACITY = 84;
export const MAX_WIDGETS_PER_PLUGIN = 8;
export const MAX_DESKTOP_WIDGET_CONFIG_BYTES = 16 * 1024;
export const MAX_DESKTOP_PLUGIN_CONFIG_BYTES = 32 * 1024;
export const MAX_DESKTOP_WIDGETS_LAYOUT_BYTES = 256 * 1024;

export type DesktopWidgetSize = "s" | "m" | "l" | "w" | "xl";
export type DesktopWidgetMaterial = "solid" | "liquid-glass" | "image" | "frameless";
export type DesktopWidgetStylePreset = "ios-solid" | "ios-glass";
export type DesktopWidgetImageFit = "cover" | "contain" | "fill";
export type DesktopWidgetImageOrder = "sequential" | "shuffle";
export type DesktopAnchor = "top-left" | "top-right" | "bottom-left" | "bottom-right" | "center";

export type DesktopWidgetImageBackground = {
  grantId: string;
  mode: "file" | "folder";
  label: string;
  fit: DesktopWidgetImageFit;
  intervalSec: number;
  order: DesktopWidgetImageOrder;
  scrim: number;
  blur: number;
};

export type DesktopWidgetAppearance = {
  preset?: DesktopWidgetStylePreset;
  material?: DesktopWidgetMaterial;
  opacity?: number;
  blur?: number;
  image?: DesktopWidgetImageBackground | null;
};

export type DesktopWidgetItem = {
  id: string;
  widgetId?: string;
  pluginId?: string;
  size: DesktopWidgetSize;
  x: number;
  y: number;
  width?: number;
  height?: number;
  monitorKey?: string | null;
  appearance?: DesktopWidgetAppearance;
  config?: Record<string, unknown>;
  hidden?: boolean;
  fresh?: true;
};

export type DesktopWidgetsSettings = {
  enabled: boolean;
  monitorKey: string | null;
  locked: boolean;
  opacity: number;
  widgets: DesktopWidgetItem[];
};

export type DesktopWidgetRect = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type HostDisplayRecord = {
  id: string;
  monitorKey: string;
  name: string | null;
  primary: boolean;
  bounds: { x: number; y: number; width: number; height: number };
  workArea: { x: number; y: number; width: number; height: number };
  scaleFactor: number;
  logicalWorkWidth: number;
  logicalWorkHeight: number;
};

export type PublicDesktopDisplay = {
  id: string;
  name: string | null;
  primary: boolean;
  bounds: { x: number; y: number; width: number; height: number };
  workArea: { x: number; y: number; width: number; height: number };
  scaleFactor: number;
};

export type PublicDesktopWidgetInstance = {
  instanceId: string;
  widgetId: string;
  ownerPlugin: string;
  display: string;
  size: DesktopWidgetSize;
  bounds: DesktopWidgetRect;
  chrome: "glass" | "frameless";
  locked: boolean;
  hidden: boolean;
  config: Record<string, Json>;
};

export type RelativePresetItem = {
  widgetId: string;
  pluginId?: string;
  size: DesktopWidgetSize;
  anchor: DesktopAnchor;
  rx: number;
  ry: number;
  rw?: number;
  rh?: number;
  displayIndex: number;
  appearance?: DesktopWidgetAppearance;
  config?: Record<string, unknown>;
};

export type DesktopLayoutPreset = {
  id: string;
  name: string;
  createdAt: number;
  opacity: number;
  items: RelativePresetItem[];
};

export type StarterWidgetKey =
  | "todos"
  | "nextMeeting"
  | "monthCalendar"
  | "timer"
  | "systemStatus";

export const STARTER_WIDGET_CATALOG: readonly {
  id: string;
  key: StarterWidgetKey;
  defaultSize: DesktopWidgetSize;
  pluginId?: string;
}[] = [
  { id: "todos", key: "todos", defaultSize: "m" },
  { id: "next-meeting", key: "nextMeeting", defaultSize: "m" },
  { id: "month-calendar", key: "monthCalendar", defaultSize: "l" },
  { id: "timer", key: "timer", defaultSize: "s" },
  { id: "system-status", key: "systemStatus", defaultSize: "s" },
];

export const BUILTIN_WIDGET_IDS: ReadonlySet<string> = new Set([
  ...STARTER_WIDGET_CATALOG.map((item) => item.id),
  "actions", "session-count", "clipboard-recent", "shelf", "music", "lyrics", "unread",
  "peripheral-battery", "screenshot-recent", "levels", "battery", "network", "launcher",
  "stopwatch", "translate", "today", "pomodoro", "streak", "focus-stats", "habits",
  "water", "note", "countdown", "world-clock", "sun", "year-progress",
  "usage:claudeCode", "usage:codex", "usage:antigravity", "usage:glm", "usage:kimi", "usage:cursor",
]);

export type ExternalWidgetSummary = {
  id: string;
  pluginId: string;
  name: string;
  defaultSize: DesktopWidgetSize;
};

export type BaseWidgetsViewState = {
  supported: boolean;
  open: boolean;
  visible: boolean;
  settings: DesktopWidgetsSettings;
  displays: HostDisplayRecord[];
  externalWidgets: ExternalWidgetSummary[];
  presets: { id: string; name: string; widgets: number }[];
};
