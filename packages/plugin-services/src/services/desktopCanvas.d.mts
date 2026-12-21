import type { ServiceDefinition } from "../define.mjs";
import type { DesktopWidgetSize } from "./desktopWidgets.mjs";

export type DesktopCanvasMediaMode = "file" | "folder";

export declare const DESKTOP_CANVAS_MEDIA_MODES: readonly ["file", "folder"];

export type DesktopCanvasRect = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type DesktopCanvasDisplay = {
  id: string;
  monitorKey: string;
  name: string | null;
  primary: boolean;
  bounds: DesktopCanvasRect;
  workArea: DesktopCanvasRect;
  scaleFactor: number;
  logicalWorkWidth: number;
  logicalWorkHeight: number;
};

export type DesktopCanvasContributor = {
  id: string;
  active: boolean;
  restricted: boolean;
  hasLayoutPermission: boolean;
  hasSystemRead: boolean;
  canPlaceDesktopWidgets: boolean;
  ownedWidgetIds: string[] | null;
  defaultSize?: DesktopWidgetSize;
  displayName: Record<string, string> | string | null;
};

export type DesktopCanvasState = {
  supported: boolean;
  open: boolean;
  visible: boolean;
  bootstrapping: boolean;
  builtinEnabled: boolean;
  displays: DesktopCanvasDisplay[];
  plugins: DesktopCanvasContributor[];
};

export type DesktopCanvasGrantStatus = {
  granted: boolean;
  status?: string | null;
  requestId?: number | null;
  retryAfterMs?: number | null;
};

export type DesktopCanvasMediaGrant = {
  grantId: string;
  mode: DesktopCanvasMediaMode;
  label: string;
  count: number;
  paths: string[];
};

export type DesktopCanvasGrantDecisionEvent = {
  pluginId: string;
  requestId?: number | null;
  granted: boolean;
  reason?: string | null;
};

export type DesktopCanvasMethods = {
  displays(): { displays: DesktopCanvasDisplay[] };
  state(): DesktopCanvasState;
  syncOwnedWidgets(params: { ownedWidgets: Record<string, string[]> }): { synced: boolean };
  grantStatus(params?: { pluginId?: string }): DesktopCanvasGrantStatus;
  ensureAddGrant(params: { pluginId: string; prompt?: boolean }): DesktopCanvasGrantStatus;
  pickMedia(params: { mode: DesktopCanvasMediaMode }): DesktopCanvasMediaGrant | null;
  listMedia(params: { grantId: string }): DesktopCanvasMediaGrant;
  removeMedia(params: { grantId: string }): { removed: boolean };
};

export type DesktopCanvasEvents = {
  grantDecision: DesktopCanvasGrantDecisionEvent;
};

/** @since 0.3.19-beta.7 */
export const desktopCanvasV1: ServiceDefinition<DesktopCanvasMethods, DesktopCanvasEvents, {}>;
