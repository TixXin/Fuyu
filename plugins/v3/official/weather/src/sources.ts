import type { HttpFetch } from "@fuyu/plugin-base";
import type { TemperatureUnit, WeatherSourceId } from "./config.ts";
import { SourcesFailed, failureOf } from "./failures.ts";
import { FORECAST_DAYS, fetchOpenMeteo, fetchOpenMeteoCma } from "./openMeteo.ts";
import { fetchMetNo } from "./providerMetNo.ts";
import { fetchNmc } from "./providerNmc.ts";
import { fetchWttr } from "./providerWttr.ts";
import type { FetchFailure, WeatherAirQuality, WeatherForecast, WeatherPlace } from "./types.ts";

export type ConcreteSourceId = Exclude<WeatherSourceId, "auto">;

const CHINA_TIME_ZONE = "Asia/Shanghai";

export const SOURCE_CHOICES: readonly WeatherSourceId[] = [
  "auto",
  "nmc",
  "open-meteo",
  "open-meteo-cma",
  "metno",
  "wttr",
];

export function isChinaPlace(place: WeatherPlace): boolean {
  if (place.countryCode?.toUpperCase() === "CN") return true;
  if (place.country === "中国" || place.country.toLowerCase() === "china") return true;
  return (
    place.latitude >= 18 &&
    place.latitude <= 54 &&
    place.longitude >= 73 &&
    place.longitude <= 135 &&
    /[\u3400-\u9fff]/.test(`${place.name}${place.region}`)
  );
}

export function sourceChain(
  preferred: WeatherSourceId,
  place: WeatherPlace,
  autoFallback: boolean,
): ConcreteSourceId[] {
  const china = isChinaPlace(place);
  const defaults: ConcreteSourceId[] = china
    ? ["nmc", "open-meteo-cma", "metno", "open-meteo", "wttr"]
    : ["open-meteo", "metno", "wttr", "open-meteo-cma"];
  if (preferred === "auto") return defaults;
  if (!autoFallback) return [preferred];
  return [preferred, ...defaults.filter((id) => id !== preferred)];
}

export interface MultiSourceResult {
  forecast: WeatherForecast;
  sourceUsed: ConcreteSourceId;
  fallbackFrom: ConcreteSourceId | null;
  nmcStationId?: string;
  nmcAqi?: WeatherAirQuality | null;
}

async function fetchOne(
  source: ConcreteSourceId,
  place: WeatherPlace,
  units: TemperatureUnit,
  fetcher: HttpFetch,
  enrichNmcHourly: boolean,
  days: number,
): Promise<{ forecast: WeatherForecast; nmcStationId?: string; nmcAqi?: WeatherAirQuality | null }> {
  if (source === "open-meteo") {
    return { forecast: await fetchOpenMeteo(place, units, "best_match", fetcher, days) };
  }
  if (source === "open-meteo-cma") {
    return { forecast: await fetchOpenMeteoCma(place, units, fetcher, days) };
  }
  if (source === "metno") {
    const local = !place.timezone && isChinaPlace(place) ? { ...place, timezone: CHINA_TIME_ZONE } : place;
    return { forecast: await fetchMetNo(local, units, fetcher) };
  }
  if (source === "wttr") {
    return { forecast: await fetchWttr(place, units, fetcher) };
  }
  const nmc = await fetchNmc(place, units, fetcher);
  let forecast = nmc.forecast;
  if (enrichNmcHourly && (forecast.hourly.length === 0 || forecast.daily.length < days)) {
    try {
      const aux = await fetchOpenMeteoCma(place, units, fetcher, days);
      const auxDays = new Map(aux.daily.map((day) => [day.date, day]));
      const ownDates = new Set(forecast.daily.map((day) => day.date));
      const today = forecast.daily[0]?.date ?? aux.daily[0]?.date ?? "";
      forecast = {
        ...forecast,
        now: forecast.soon.length > 0 ? forecast.now : aux.now || forecast.now,
        hourly: forecast.hourly.length > 0 ? forecast.hourly : aux.hourly,
        soon: forecast.soon.length > 0 ? forecast.soon : aux.soon,
        current: {
          ...forecast.current,
          ...(aux.current.uv !== undefined ? { uv: aux.current.uv } : {}),
        },
        daily: [
          ...forecast.daily.map((day) => {
            const extra = auxDays.get(day.date);
            return {
              ...day,
              pop: day.pop || extra?.pop || 0,
              ...(extra?.uvMax !== undefined ? { uvMax: extra.uvMax } : {}),
            };
          }),
          ...aux.daily.filter((day) => !ownDates.has(day.date) && day.date >= today),
        ].sort((a, b) => a.date.localeCompare(b.date)),
      };
    } catch {
      forecast = nmc.forecast;
    }
  }
  return { forecast, nmcStationId: nmc.stationId, nmcAqi: nmc.aqi };
}

export async function fetchWeatherWithFallback(
  place: WeatherPlace,
  units: TemperatureUnit,
  preferred: WeatherSourceId,
  autoFallback: boolean,
  fetcher: HttpFetch,
  days: number = FORECAST_DAYS,
): Promise<MultiSourceResult> {
  const chain = sourceChain(preferred, place, autoFallback);
  const failures: FetchFailure[] = [];
  let message = "All weather sources failed";
  for (let i = 0; i < chain.length; i += 1) {
    const source = chain[i];
    try {
      const enrich = source === "nmc" && (preferred === "auto" || autoFallback);
      const res = await fetchOne(source, place, units, fetcher, enrich, days);
      const fallbackFrom = preferred !== "auto" && source !== preferred ? preferred : null;
      return {
        forecast: res.forecast,
        sourceUsed: source,
        fallbackFrom,
        nmcStationId: res.nmcStationId,
        nmcAqi: res.nmcAqi,
      };
    } catch (error) {
      if (failures.length === 0) message = `${source}: ${error instanceof Error ? error.message : String(error)}`;
      failures.push(failureOf(source, error));
    }
  }
  throw new SourcesFailed(message, failures);
}
