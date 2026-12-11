import type { ServiceDefinition } from "../define.mjs";

export type WindowsManageScope = "read" | "write";
export type WindowsManageWriteMethod = "focus" | "move" | "resize" | "minimize" | "snap";
export type SnapLayout =
  | "left-half"
  | "right-half"
  | "top-half"
  | "bottom-half"
  | "top-left"
  | "top-right"
  | "bottom-left"
  | "bottom-right"
  | "maximize"
  | "center";

export type ManagedRect = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type ManagedDisplay = {
  id: string;
  rect: ManagedRect;
  workArea: ManagedRect;
  scale: number;
  primary: boolean;
};

export type ManagedWindow = {
  id: string;
  title: string;
  app: string;
  pid: number;
  rect: ManagedRect;
  display: string;
  focused: boolean;
  minimized: boolean;
  maximized: boolean;
};

export type ManagedWindowList = {
  windows: ManagedWindow[];
  displays: ManagedDisplay[];
  at: number;
};

export type WindowsManagePermissionStatus = {
  declared: Record<WindowsManageScope, boolean>;
  granted: Record<WindowsManageScope, boolean>;
  osReady: boolean;
};

export type SnapDisplayTarget = "current" | "next" | "previous" | (string & {});

export type WindowsManageMethods = {
  permissions(): WindowsManagePermissionStatus;
  list(params?: { includeMinimized?: boolean }): ManagedWindowList;
  focus(params: { id: string }): ManagedWindow;
  move(params: { id: string; x: number; y: number }): ManagedWindow;
  resize(params: { id: string; width: number; height: number }): ManagedWindow;
  minimize(params: { id: string }): ManagedWindow;
  snap(params: { id: string; layout: SnapLayout; display?: SnapDisplayTarget }): ManagedWindow;
};

export type WindowsManageEvents = {};

export declare const WINDOWS_MANAGE_SCOPES: readonly WindowsManageScope[];
export declare const WINDOWS_MANAGE_WRITE_METHODS: readonly WindowsManageWriteMethod[];
export declare const SNAP_LAYOUTS: readonly SnapLayout[];

/** @since 0.3.17-beta.5 */
export const windowsManageV1: ServiceDefinition<WindowsManageMethods, WindowsManageEvents, {}>;
