import type { ServiceDefinition } from "../define.mjs";

export type FuyuWorldClockTimeFormat = "system" | "24" | "12";

export type FuyuWorldClockCity = {
  id: string;
  timeZone: string;
  labelZh: string;
  labelEn: string;
  shortCode: string;
  pinned: boolean;
  name?: string;
};

export type FuyuWorldClockCitiesResult = {
  cities: FuyuWorldClockCity[];
  focusedId: string | null;
  timeFormat: FuyuWorldClockTimeFormat;
  showSeconds: boolean;
  at: number;
};

export type FuyuWorldClockFocusedResult = {
  city: FuyuWorldClockCity | null;
  total: number;
  timeFormat: FuyuWorldClockTimeFormat;
  showSeconds: boolean;
  at: number;
};

export type FuyuWorldClockMethods = {
  /** Returns the user's configured world clock cities and display format from @fuyu/world-clock. */
  cities(): FuyuWorldClockCitiesResult;
  /** Returns the currently pinned/focused city from @fuyu/world-clock. */
  focused(): FuyuWorldClockFocusedResult;
};

export type FuyuWorldClockEvents = {
  /** Fired whenever the configured cities, focused city or time format change. */
  changed: FuyuWorldClockCitiesResult;
};

/** @since 0.3.17-beta.3 */
export declare const fuyuWorldClockV1: ServiceDefinition<FuyuWorldClockMethods, FuyuWorldClockEvents, Record<never, never>>;
