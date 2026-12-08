export const DESKTOP_WIDGETS_STORAGE_KEY = "fuyu-desktop-widgets";

export type DesktopWidgetSize = "s" | "m" | "l";

export type DesktopWidgetItem = {
  id: string;
  size: DesktopWidgetSize;
  x: number;
  y: number;
  monitorKey?: string | null;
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

export type StarterDesktopWidgetSpec = {
  id: string;
  textKey: "todos" | "nextMeeting" | "monthCalendar" | "weather" | "timer" | "systemStatus";
  defaultSize: DesktopWidgetSize;
  sizes: readonly DesktopWidgetSize[];
};

export const STARTER_DESKTOP_WIDGETS: readonly StarterDesktopWidgetSpec[] = [
  { id: "todos", textKey: "todos", defaultSize: "m", sizes: ["m", "l"] },
  { id: "next-meeting", textKey: "nextMeeting", defaultSize: "m", sizes: ["m", "l"] },
  { id: "month-calendar", textKey: "monthCalendar", defaultSize: "l", sizes: ["l"] },
  { id: "weather", textKey: "weather", defaultSize: "m", sizes: ["s", "m", "l"] },
  { id: "timer", textKey: "timer", defaultSize: "s", sizes: ["s"] },
  { id: "system-status", textKey: "systemStatus", defaultSize: "s", sizes: ["s"] },
];
