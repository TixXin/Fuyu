import type { ServiceDefinition } from "../define.mjs";

export type FuyuWeatherPlace = {
  id?: string;
  name: string;
  region: string;
  country: string;
  countryCode?: string;
  latitude: number;
  longitude: number;
  timezone?: string;
};

export type FuyuWeatherCurrent = {
  temp: number;
  feels: number;
  humidity: number;
  wind: number;
  code: number;
  day: number;
  mm: number;
  uv?: number;
};

export type FuyuWeatherHour = {
  time: string;
  temp: number;
  pop: number;
  code: number;
  day: number;
  wind?: number;
  uv?: number;
};

export type FuyuWeatherDay = {
  date: string;
  code: number;
  max: number;
  min: number;
  pop: number;
  sunrise?: string;
  sunset?: string;
  uvMax?: number;
};

export type FuyuWeatherAirQuality = {
  usAqi: number;
  pm25: number | null;
  pm10: number | null;
  time: string;
};

export type FuyuWeatherUnit = "celsius" | "fahrenheit";

export type FuyuWeatherCurrentResult = {
  ready: boolean;
  unit: FuyuWeatherUnit;
  place: FuyuWeatherPlace | null;
  current: FuyuWeatherCurrent | null;
  aqi: FuyuWeatherAirQuality | null;
  fetchedAt: number | null;
  updatedAt: number;
};

export type FuyuWeatherForecastResult = FuyuWeatherCurrentResult & {
  now: string | null;
  hourly: FuyuWeatherHour[];
  daily: FuyuWeatherDay[];
};

export type FuyuWeatherLocationResult = {
  place: FuyuWeatherPlace | null;
  activeCityId: string;
  updatedAt: number;
};

export type FuyuWeatherMethods = {
  /** Returns the active city's current weather, air quality and temperature unit from @fuyu/weather. */
  current(): FuyuWeatherCurrentResult;
  /** Returns the active city's current weather along with hourly and daily forecasts from @fuyu/weather. */
  forecast(): FuyuWeatherForecastResult;
  /** Returns the active city metadata configured in @fuyu/weather. */
  location(): FuyuWeatherLocationResult;
};

export type FuyuWeatherEvents = {
  /** Fired whenever the active city's weather snapshot or location changes. */
  changed: FuyuWeatherCurrentResult;
};

/** @since 0.3.17-beta.1 */
export declare const fuyuWeatherV1: ServiceDefinition<FuyuWeatherMethods, FuyuWeatherEvents, Record<never, never>>;
