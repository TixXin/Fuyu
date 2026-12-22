export const DESKTOP_WIDGETS_STORAGE_KEY = "fuyu-desktop-widgets";

export type DesktopWidgetSize = "s" | "m" | "l" | "w" | "xl";

export type DesktopWidgetMaterial = "solid" | "liquid-glass" | "image" | "frameless";

export type DesktopWidgetStylePreset = "ios-solid" | "ios-glass";

export type DesktopWidgetImageFit = "cover" | "contain" | "fill";

export type DesktopWidgetImageOrder = "sequential" | "shuffle";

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

export type DesktopWidgetsStatus = {
  supported: boolean;
  open: boolean;
  visible: boolean;
  suspended: boolean;
  monitorKey: string | null;
  monitorKeys?: string[];
  platform: string;
};

export type DesktopMonitorInfo = {
  key: string;
  name: string;
  width: number;
  height: number;
  scaleFactor: number;
  isPrimary: boolean;
  workWidth?: number;
  workHeight?: number;
};

export type DesktopWidgetRect = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type DesktopWidgetsVisibility = {
  visible: boolean;
  occluded: boolean;
  suspended: boolean;
};

export type DesktopMediaGrantInfo = {
  grantId: string;
  mode: "file" | "folder";
  label: string;
  count: number;
  paths: string[];
};
