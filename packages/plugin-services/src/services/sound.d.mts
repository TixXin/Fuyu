import type { ServiceDefinition } from "../define.mjs";

export type SoundEvent =
  | "start"
  | "complete"
  | "error"
  | "approval"
  | "question"
  | "ack"
  | "compact"
  | "idle"
  | "quotaLow"
  | "quotaReset"
  | "notify"
  | "warning";

export declare const SOUND_EVENTS: readonly SoundEvent[];
export declare const SOUND_MIN_INTERVAL_MS: number;

export type SoundPlayParams = {
  /** Semantic event name to play. */
  event: SoundEvent;
  /** Optional sound pack id (defaults to the active user pack or built-in fallback). */
  pack?: string;
  /** Optional volume multiplier in `[0, 1]`. */
  volume?: number;
};

export type SoundPlayResult = {
  played: boolean;
  reason?: "muted" | "quiet-hours" | "throttled";
};

export type SoundPackSummary = {
  id: string;
  name: string | Record<string, string>;
  description?: string | Record<string, string>;
  plugin: string | null;
  builtin: boolean;
  events: SoundEvent[];
};

export type SoundPolicyParams = {
  muted?: boolean;
  quietHours?: boolean;
};

export type SoundPlayRequestEvent = {
  event: SoundEvent;
  pack: string | null;
  volume: number | null;
  plugin: string | null;
  at: number;
};

export type SoundMethods = {
  /** Request playback of a semantic sound event, subject to user mute/quiet settings and per-plugin rate limiting. */
  play(params: SoundPlayParams): SoundPlayResult;
  /** List built-in, local, and plugin-contributed sound packs. */
  packs(): SoundPackSummary[];
  /** List supported semantic sound event names. */
  events(): SoundEvent[];
  /** Island window only: sync user mute and quiet-hours state. */
  setPolicy(params: SoundPolicyParams): { muted: boolean; quietHours: boolean };
  /** Island window only: sync locally installed sound packs from `<fuyu_home>/sound-packs/`. */
  reportPacks(params: { packs: SoundPackSummary[] }): SoundPackSummary[];
};

export type SoundEvents = {
  /** Fired when the list of available sound packs changes. */
  changed: { packs: SoundPackSummary[] };
  /** Fired when a sound playback request passes mute and throttle checks. */
  playRequested: SoundPlayRequestEvent;
};

/** @since 0.3.18-beta.1 */
export declare const soundV1: ServiceDefinition<SoundMethods, SoundEvents, Record<never, never>>;
