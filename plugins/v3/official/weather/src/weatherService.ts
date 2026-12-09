import type { Context, HttpFetch, PluginSetupState } from "@fuyu/plugin-base";
import {
  fuyuWeatherV1,
  type FuyuWeatherCurrentResult,
  type FuyuWeatherForecastResult,
  type FuyuWeatherLocationResult,
  type FuyuWeatherPlace,
} from "@fuyu/plugin-services";
import type { WeatherPlace, WeatherState } from "./types.ts";

function toPublicPlace(place: WeatherPlace | null): FuyuWeatherPlace | null {
  if (!place) return null;
  return {
    ...(place.id ? { id: place.id } : {}),
    name: place.name,
    region: place.region,
    country: place.country,
    ...(place.countryCode ? { countryCode: place.countryCode } : {}),
    latitude: place.latitude,
    longitude: place.longitude,
    ...(place.timezone ? { timezone: place.timezone } : {}),
  };
}

export function buildWeatherCurrent(state: WeatherState): FuyuWeatherCurrentResult {
  const place = toPublicPlace(state.place);
  const current = state.forecast?.current ?? null;
  return {
    ready: Boolean(place && current),
    unit: state.config.units,
    place,
    current,
    aqi: state.aqi,
    fetchedAt: state.fetchedAt,
    updatedAt: state.updatedAt,
  };
}

export function buildWeatherForecast(state: WeatherState): FuyuWeatherForecastResult {
  return {
    ...buildWeatherCurrent(state),
    now: state.forecast?.now ?? null,
    hourly: state.forecast?.hourly ?? [],
    daily: state.forecast?.daily ?? [],
  };
}

export function buildWeatherLocation(state: WeatherState): FuyuWeatherLocationResult {
  return {
    place: toPublicPlace(state.place),
    activeCityId: state.activeCityId,
    updatedAt: state.updatedAt,
  };
}

type SetupApi = { settings?: { setup?: (state: PluginSetupState) => Promise<void> | void } };
type HttpApi = { http?: { fetch?: HttpFetch } };

export function reportSetup(ctx: Context, state: PluginSetupState): void {
  try {
    void Promise.resolve((ctx as unknown as SetupApi).settings?.setup?.(state)).catch(() => {});
  } catch {
    return;
  }
}

export function resolveFetcher(ctx: Context): HttpFetch {
  return (input, init) => {
    const httpFetch = (ctx as unknown as HttpApi).http?.fetch;
    return httpFetch ? httpFetch(input, init) : fetch(input, init);
  };
}

export function registerWeatherService(ctx: Context, getState: () => WeatherState): { notifyChanged: (state: WeatherState) => void } {
  const services = (ctx as unknown as { services?: { provide?: Context["services"]["provide"] } }).services;
  if (typeof services?.provide !== "function") {
    return { notifyChanged: () => {} };
  }
  const provider = services.provide(fuyuWeatherV1, {
    current: () => buildWeatherCurrent(getState()),
    forecast: () => buildWeatherForecast(getState()),
    location: () => buildWeatherLocation(getState()),
  });
  return {
    notifyChanged(state) {
      try {
        provider.emit("changed", buildWeatherCurrent(state));
      } catch {
        return;
      }
    },
  };
}
