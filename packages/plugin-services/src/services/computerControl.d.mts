import type { ServiceDefinition } from "../define.mjs";

export type ComputerControlAction = "press" | "setValue" | "focus" | "pasteText" | "keyCombo";

export type ComputerControlErrorCode =
  | "STALE_REF"
  | "SCREEN_LOCKED"
  | "RESTRICTED_APP"
  | "NO_PERMISSION"
  | "RATE_LIMITED"
  | "WINDOW_GONE"
  | "UNSUPPORTED"
  | "FAILED";

export type ComputerBounds = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type ComputerWindow = {
  windowId: number;
  pid: number;
  appName: string;
  bundleOrExe: string;
  title: string;
  bounds: ComputerBounds;
  isFocused: boolean;
  isMinimized: boolean;
  restricted: boolean;
};

export type ComputerNode = {
  ref: string;
  role: string;
  name: string;
  value?: string;
  bounds: ComputerBounds;
  actions: ComputerControlAction[];
  enabled: boolean;
  focused: boolean;
};

export type ComputerSnapshot = {
  generationId: string;
  windowId: number;
  takenAt: number;
  elapsedMs: number;
  truncated: boolean;
  nodes: ComputerNode[];
};

export type ComputerActParams = {
  generationId: string;
  windowId: number;
  ref: string;
  action: ComputerControlAction;
  value?: string;
  allowForeground?: boolean;
};

export type ComputerActResult = {
  ok: boolean;
  mode?: "background" | "foreground-paste";
  errorCode?: ComputerControlErrorCode;
};

export type ComputerCapture = {
  mime: "image/jpeg" | "image/webp";
  width: number;
  height: number;
  base64: string;
};

export type ComputerControlPermissionStatus = {
  readDeclared: boolean;
  controlDeclared: boolean;
  controlGranted: boolean;
};

export type ComputerControlMethods = {
  permissions(): ComputerControlPermissionStatus;
  listWindows(): { windows: ComputerWindow[] };
  snapshot(params: { windowId: number; maxDepth?: number; interactiveOnly?: boolean }): ComputerSnapshot;
  act(params: ComputerActParams): ComputerActResult;
  captureWindow(params: { windowId: number; maxWidth?: number; quality?: number }): ComputerCapture;
  stop(): { stopped: boolean; until: number };
};

export declare const COMPUTER_CONTROL_ACTIONS: readonly ComputerControlAction[];
export declare const COMPUTER_CONTROL_ERROR_CODES: readonly ComputerControlErrorCode[];

/** @since 0.3.17-beta.5 */
export const computerControlV1: ServiceDefinition<ComputerControlMethods, {}, {}>;
