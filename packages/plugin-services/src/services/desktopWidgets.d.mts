import type { Json } from "@fuyu/plugin-base/services";
import type { ServiceDefinition } from "../define.mjs";

export type DesktopWidgetSize = "s" | "m" | "l" | "w" | "xl";

export type DesktopWidgetChrome = "glass" | "frameless";

export type DesktopWidgetAnchor = "top-left" | "top-right" | "bottom-left" | "bottom-right" | "center";

export type DesktopWidgetChangeKind = "bounds" | "display" | "config" | "visibility";

export type DesktopWidgetBounds = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type DesktopDisplay = {
  id: string;
  name: string | null;
  primary: boolean;
  bounds: DesktopWidgetBounds;
  workArea: DesktopWidgetBounds;
  scaleFactor: number;
};

export type DesktopWidgetInstance = {
  instanceId: string;
  widgetId: string;
  ownerPlugin: string;
  /** Matches `DesktopDisplay.id` when the caller declares `"system:read"`; otherwise a stable opaque identifier per display. */
  display: string;
  size: DesktopWidgetSize;
  bounds: DesktopWidgetBounds;
  chrome: DesktopWidgetChrome;
  locked: boolean;
  hidden: boolean;
  config: Record<string, Json>;
};

export type DesktopWidgetsStatusResult = {
  supported: boolean;
  enabled: boolean;
  visible: boolean;
  locked: boolean;
  /** Present when the caller declares `"system:read"` in `fuyu.permissions`. */
  displays?: DesktopDisplay[];
};

export type DesktopWidgetAddFailureReason = "limit" | "no-space" | "denied" | "not-foreground" | "unknown-widget";

export type DesktopWidgetAddParams = {
  widgetId: string;
  size?: DesktopWidgetSize;
  display?: string;
  anchor?: DesktopWidgetAnchor;
  position?: { x: number; y: number };
  dimensions?: { width: number; height: number };
  config?: Record<string, Json>;
  chrome?: DesktopWidgetChrome;
};

export type DesktopWidgetAddResult =
  | { placed: true; instanceId: string; instance: DesktopWidgetInstance }
  | { placed: false; reason: DesktopWidgetAddFailureReason };

export type DesktopWidgetUpdateFailureReason = "locked" | "not-found" | "no-space";

export type DesktopWidgetUpdateParams = {
  instanceId: string;
  bounds?: Partial<DesktopWidgetBounds>;
  display?: string;
  config?: Record<string, Json>;
  hidden?: boolean;
};

export type DesktopWidgetUpdateResult = {
  updated: boolean;
  reason?: DesktopWidgetUpdateFailureReason;
  instance?: DesktopWidgetInstance;
};

export type DesktopWidgetRemoveParams = {
  instanceId: string;
};

export type DesktopWidgetRemoveResult = {
  removed: boolean;
};

export type DesktopWidgetsMethods = {
  status(): DesktopWidgetsStatusResult;
  list(): { instances: DesktopWidgetInstance[] };
  add(params: DesktopWidgetAddParams): DesktopWidgetAddResult;
  update(params: DesktopWidgetUpdateParams): DesktopWidgetUpdateResult;
  remove(params: DesktopWidgetRemoveParams): DesktopWidgetRemoveResult;
};

export type DesktopWidgetsEvents = {
  instanceAdded: { instanceId: string; widgetId: string; ownerPlugin: string; instance: DesktopWidgetInstance };
  instanceRemoved: { instanceId: string; widgetId: string; ownerPlugin: string };
  instanceChanged: { instanceId: string; instance: DesktopWidgetInstance; change: DesktopWidgetChangeKind };
};

export declare const DESKTOP_WIDGETS_MAX_PER_PLUGIN: 8;
export declare const DESKTOP_WIDGET_SIZES: readonly DesktopWidgetSize[];
export declare const DESKTOP_WIDGET_CHROMES: readonly DesktopWidgetChrome[];
export declare const DESKTOP_WIDGET_ANCHORS: readonly DesktopWidgetAnchor[];
export declare const DESKTOP_WIDGET_CHANGE_KINDS: readonly DesktopWidgetChangeKind[];

/** Experimental host service for managing desktop widget instances. @since 0.3.18-beta.3 */
export declare const fuyuDesktopWidgetsV1: ServiceDefinition<DesktopWidgetsMethods, DesktopWidgetsEvents, {}>;
