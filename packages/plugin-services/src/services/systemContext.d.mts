import type { ServiceDefinition } from "../define.mjs";

export type SystemContextEvent = "app" | "idle" | "lock" | "sleep" | "power" | "network" | "displays";

export interface SystemApp {
  name: string;
  id: string | null;
}

export interface SystemIdle {
  idle: boolean;
  seconds: number;
}

export interface SystemLock {
  locked: boolean;
}

export interface SystemSleep {
  asleep: boolean;
  /** When the computer was last seen awake before it slept, in ms since the epoch (within the 2-second poll). Sent with `asleep: false` since 2026-12-03. */
  since?: number | null;
}

export interface SystemPower {
  onBattery: boolean | null;
  percent: number | null;
  saver: boolean | null;
}

export interface SystemNetwork {
  online: boolean;
  kind: "wifi" | "ethernet" | "cellular" | "other" | null;
  metered: boolean | null;
}

export interface SystemDisplays {
  count: number;
  primary: { width: number; height: number; scale: number } | null;
}

export interface SystemSnapshot {
  app: SystemApp | null;
  idle: SystemIdle;
  locked: boolean | null;
  power: SystemPower;
  network: SystemNetwork;
  displays: SystemDisplays;
}

export type SystemContextMethods = {
  snapshot(): SystemSnapshot;
};

export type SystemContextEvents = {
  app: SystemApp;
  idle: SystemIdle;
  lock: SystemLock;
  sleep: SystemSleep;
  power: SystemPower;
  network: SystemNetwork;
  displays: SystemDisplays;
};

export declare const SYSTEM_CONTEXT_EVENTS: readonly SystemContextEvent[];
export declare const IDLE_AFTER_SECONDS: number;
/** @since 0.3.16-beta.2 */
export const systemContextV1: ServiceDefinition<SystemContextMethods, SystemContextEvents, {}>;
