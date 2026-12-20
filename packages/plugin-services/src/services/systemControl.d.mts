import type { ServiceDefinition } from "../define.mjs";

export type SystemControlScope = "audio" | "display" | "power" | "apps" | "radio";
export type SystemPowerAction = "lock" | "sleep" | "displayOff";
export type SystemControlWriteMethod =
  | "setVolume"
  | "setMuted"
  | "setAudioOutput"
  | "setBrightness"
  | "setKeepAwake"
  | "launchApp"
  | "trimMemoryApps"
  | "power"
  | "setRadio";

export type SystemControlLevels = {
  volume: number | null;
  muted: boolean;
  brightness: number | null;
  brightnessSettable: boolean;
};

export type SystemAudioOutput = {
  id: string;
  name: string;
  kind: "bluetooth" | "headphones" | "headset" | "speaker" | "monitor" | "usb" | "other";
  isDefault: boolean;
};

export type SystemAudioOutputs = {
  outputs: SystemAudioOutput[];
};

export type SystemStatsMemory = {
  used: number;
  total: number;
};

export type SystemStatsNetwork = {
  down: number;
  up: number;
};

export type SystemStatsBattery = {
  level: number | null;
  pluggedIn: boolean;
  charging: boolean;
  remainingMinutes: number | null;
  timeToFullMinutes: number | null;
  currentMwh: number | null;
  fullChargeMwh: number | null;
  designMwh: number | null;
  healthPercent: number | null;
  rateMw: number | null;
};

export type SystemControlStats = {
  cpu: number | null;
  memory: SystemStatsMemory | null;
  network: SystemStatsNetwork | null;
  battery: SystemStatsBattery | null;
};

export type SystemMemoryApp = {
  key: string;
  name: string;
  memoryBytes: number;
  processCount: number;
  protected: "selfApp" | "system" | "fullscreen" | "foreground" | null;
  canTrim: boolean;
};

export type SystemTopMemoryApps = {
  apps: SystemMemoryApp[];
  trimSupported: boolean;
  reclaimableCount: number;
  at: number;
};

export type SystemKeepAwakeStatus = {
  active: boolean;
  agentActive: boolean;
  manualActive: boolean;
  keepDisplay: boolean;
  manualExpiresAt: number | null;
  pluginHolders: number;
  heldByPlugin: boolean;
};

export type SystemControlSnapshot = {
  levels: SystemControlLevels;
  audioOutputs: SystemAudioOutput[];
  stats: SystemControlStats;
  keepAwake: SystemKeepAwakeStatus;
  at: number;
};

export type SystemControlPermissionStatus = {
  readDeclared: boolean;
  declared: Record<SystemControlScope, boolean>;
  granted: Record<SystemControlScope, boolean>;
};

export type SystemLaunchAppParams =
  | { target: string; path?: never }
  | { path: string; target?: never };

export type SystemLaunchAppResult = {
  launched: true;
};

export type SystemTrimMemoryResult = {
  trimmedApps: number;
  trimmedProcesses: number;
  skippedProtected: number;
  freedBytes: number;
  beforeBytes: number;
  afterBytes: number;
};

export type SystemRect = {
  x: number;
  y: number;
  width: number;
  height: number;
};

/**
 * One screen; `bounds` and `workArea` are in desktop physical pixels.
 * Dividing by `scaleFactor` yields logical pixels on single displays and uniform-scale multi-monitor setups;
 * on Windows mixed-DPI setups do not pass `bounds.x / scaleFactor` directly to `ctx.windows` (use `displayId` / `anchor` instead).
 */
export type SystemDisplay = {
  id: string;
  name: string | null;
  primary: boolean;
  bounds: SystemRect;
  workArea: SystemRect;
  scaleFactor: number;
};

/** `null` when the computer has no such radio or Fuyu may not read it (macOS Bluetooth needs Fuyu's Bluetooth permission). */
export type SystemRadios = {
  bluetooth: boolean | null;
  wifi: boolean | null;
};

export type SystemControlChangeKind = "levels" | "audioOutputs" | "keepAwake" | "grants";

export type SystemControlMethods = {
  permissions(): SystemControlPermissionStatus;
  snapshot(): SystemControlSnapshot;
  levels(): SystemControlLevels;
  audioOutputs(): SystemAudioOutputs;
  stats(): SystemControlStats;
  topMemoryApps(params?: { limit?: number }): SystemTopMemoryApps;
  keepAwakeStatus(): SystemKeepAwakeStatus;
  setVolume(params: { level: number }): SystemControlLevels;
  setMuted(params: { muted: boolean }): SystemControlLevels;
  setAudioOutput(params: { id: string }): SystemAudioOutputs;
  setBrightness(params: { level: number }): SystemControlLevels;
  setKeepAwake(params: { active: boolean; keepDisplay?: boolean }): SystemKeepAwakeStatus;
  launchApp(params: SystemLaunchAppParams): SystemLaunchAppResult;
  trimMemoryApps(): SystemTrimMemoryResult;
  /** @since 0.3.17-beta.6 Every screen's rectangle, work area and scale. Needs `system:read`. */
  displays(): { displays: SystemDisplay[] };
  /** @since 0.3.17-beta.6 Bluetooth and Wi-Fi on or off. Needs `system:read`. */
  radios(): SystemRadios;
  /** @since 0.3.17-beta.6 Locks the screen, sleeps the computer or turns the screens off. Needs `system:power` and the user's switch. */
  power(params: { action: SystemPowerAction }): { done: true };
  /** @since 0.3.17-beta.6 Switches Bluetooth and/or Wi-Fi. Needs `system:radio` and the user's switch. */
  setRadio(params: { bluetooth?: boolean; wifi?: boolean }): SystemRadios;
};

export type SystemControlEvents = {
  changed: { kind: SystemControlChangeKind; at: number };
};

export declare const SYSTEM_CONTROL_SCOPES: readonly SystemControlScope[];
export declare const SYSTEM_CONTROL_WRITE_METHODS: readonly SystemControlWriteMethod[];
export declare const SYSTEM_POWER_ACTIONS: readonly SystemPowerAction[];

/** @since 0.3.17-beta.1 */
export const systemControlV1: ServiceDefinition<SystemControlMethods, SystemControlEvents, {}>;
