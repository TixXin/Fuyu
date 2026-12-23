import type { ServiceDefinition } from "../define.mjs";

export type FuyuCountdownCalendar = "solar" | "lunar";
export type FuyuCountdownKind = "countdown" | "anniversary";

export type FuyuCountdownLunarDate = {
  month: number;
  day: number;
  leap?: boolean;
};

/** `weekdays` uses 0 for Sunday to 6 for Saturday. */
export type FuyuCountdownRepeatRule = { every: "month" } | { every: "week"; weekdays: number[] };

export type FuyuCountdownEntry = {
  id: string;
  title: string;
  date: string;
  effectiveDate: string;
  daysLeft: number;
  past: boolean;
  today: boolean;
  calendar: FuyuCountdownCalendar;
  lunar?: FuyuCountdownLunarDate;
  pinned: boolean;
  kind: FuyuCountdownKind;
  /** True only when the date repeats every year. */
  repeat: boolean;
  /** Set when the date repeats monthly or weekly (@fuyu/countdown 1.5.0 and later); `effectiveDate` and `daysLeft` already follow it. */
  repeatRule?: FuyuCountdownRepeatRule;
};

export type FuyuCountdownListResult = {
  items: FuyuCountdownEntry[];
  primaryId: string | null;
  sample: boolean;
  at: number;
};

export type FuyuCountdownPrimaryResult = {
  item: FuyuCountdownEntry | null;
  total: number;
  sample: boolean;
  at: number;
};

export type FuyuCountdownMethods = {
  /** Returns all configured countdowns and anniversaries with precomputed day deltas from @fuyu/countdown. */
  list(): FuyuCountdownListResult;
  /** Returns the primary (pinned or nearest upcoming) countdown item from @fuyu/countdown. */
  primary(): FuyuCountdownPrimaryResult;
};

export type FuyuCountdownEvents = {
  /** Fired whenever the countdown list, pinned item or settings change. */
  changed: FuyuCountdownListResult;
};

/** @since 0.3.17-beta.3 */
export declare const fuyuCountdownV1: ServiceDefinition<FuyuCountdownMethods, FuyuCountdownEvents, Record<never, never>>;
