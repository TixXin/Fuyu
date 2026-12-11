import type { ServiceDefinition } from "../define.mjs";

export type PointerMonitorScope = "region" | "global";

export type PointerMonitorRegionSpec = {
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  enterDelayMs?: number;
  leaveDelayMs?: number;
};

export type PointerMonitorPermissionStatus = {
  declared: Record<PointerMonitorScope, boolean>;
  granted: Record<PointerMonitorScope, boolean>;
  osReady: boolean;
};

export type PointerMonitorSetRegionsResult = {
  count: number;
};

export type PointerMonitorSubscribeResult = {
  active: boolean;
  throttleMs: number;
};

export type PointerMonitorUnsubscribeResult = {
  cleared: boolean;
};

export type PointerMonitorRegionEvent = {
  regionId: string;
  x: number;
  y: number;
  at: number;
};

export type PointerMonitorMoveEvent = {
  x: number;
  y: number;
  at: number;
};

export type PointerMonitorPausedEvent = {
  paused: boolean;
  reason: "locked" | "sensitive-app" | "settings-focused" | null;
};

export type PointerMonitorMethods = {
  permissions(): PointerMonitorPermissionStatus;
  setRegions(params: { regions: PointerMonitorRegionSpec[] }): PointerMonitorSetRegionsResult;
  subscribe(params?: { throttleMs?: number }): PointerMonitorSubscribeResult;
  unsubscribe(): PointerMonitorUnsubscribeResult;
};

export type PointerMonitorEvents = {
  regionEnter: PointerMonitorRegionEvent;
  regionLeave: PointerMonitorRegionEvent;
  move: PointerMonitorMoveEvent;
  paused: PointerMonitorPausedEvent;
};

export declare const POINTER_MONITOR_SCOPES: readonly PointerMonitorScope[];

/** @since 0.3.17-beta.4 */
export const pointerMonitorV1: ServiceDefinition<PointerMonitorMethods, PointerMonitorEvents, {}>;
