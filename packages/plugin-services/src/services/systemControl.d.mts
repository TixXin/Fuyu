import type { ServiceDefinition } from "../define.mjs";

export type SystemControlScope = "audio" | "display" | "power" | "apps";
export type SystemControlWriteMethod =
  | "setVolume"
  | "setMuted"
  | "setAudioOutput"
  | "setBrightness"
  | "setKeepAwake"
  | "launchApp"
  | "trimMemoryApps";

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

export type SystemControlChangeKind = "levels" | "audioOutputs" | "keepAwake";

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
};

export type SystemControlEvents = {
  changed: { kind: SystemControlChangeKind; at: number };
};

export declare const SYSTEM_CONTROL_SCOPES: readonly SystemControlScope[];
export declare const SYSTEM_CONTROL_WRITE_METHODS: readonly SystemControlWriteMethod[];

/** @since 0.3.17-beta.1 */
export const systemControlV1: ServiceDefinition<SystemControlMethods, SystemControlEvents, {}>;
