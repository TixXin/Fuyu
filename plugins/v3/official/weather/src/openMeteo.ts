import type { HttpFetch } from "@fuyu/plugin-base";
import { coordsId, type TemperatureUnit } from "./config.ts";
import { httpError } from "./failures.ts";
import type { WeatherAirQuality, WeatherDay, WeatherForecast, WeatherHour, WeatherPlace } from "./types.ts";

export const REQUEST_TIMEOUT_MS = 12_000;
export const FORECAST_DAYS = 7;

interface GeoResult {
  name?: string;
  admin1?: string;
  admin2?: string;
  country?: string;
  country_code?: string;
  latitude?: number;
  longitude?: number;
  timezone?: string;
}

interface ForecastResponse {
  timezone?: string;
  utc_offset_seconds?: number;
  current?: {
    time?: string;
    temperature_2m?: number | null;
    apparent_temperature?: number | null;
    relative_humidity_2m?: number | null;
    weather_code?: number | null;
    is_day?: number | null;
    wind_speed_10m?: number | null;
    precipitation?: number | null;
  };
  hourly?: {
    time?: string[];
    temperature_2m?: Array<number | null>;
    precipitation_probability?: Array<number | null>;
    weather_code?: Array<number | null>;
    is_day?: Array<number | null>;
    wind_speed_10m?: Array<number | null>;
    uv_index?: Array<number | null>;
  };
  daily?: {
    time?: string[];
    weather_code?: Array<number | null>;
    temperature_2m_max?: Array<number | null>;
    temperature_2m_min?: Array<number | null>;
    precipitation_probability_max?: Array<number | null>;
    sunrise?: string[];
    sunset?: string[];
    uv_index_max?: Array<number | null>;
  };
  minutely_15?: {
    time?: string[];
    precipitation?: Array<number | null>;
  };
}

interface AirQualityResponse {
  current?: {
    time?: string;
    us_aqi?: number;
    pm2_5?: number;
    pm10?: number;
  };
}

const defaultFetch: HttpFetch = (input, init) => fetch(input, init);

function timeoutSignal(): AbortSignal | undefined {
  if (typeof AbortSignal !== "undefined" && typeof AbortSignal.timeout === "function") {
    return AbortSignal.timeout(REQUEST_TIMEOUT_MS);
  }
  return undefined;
}

async function getJson<T>(url: URL, fetcher: HttpFetch = defaultFetch): Promise<T> {
  const signal = timeoutSignal();
  const init: Record<string, unknown> = {
    headers: { Accept: "application/json" },
  };
  if (signal) init.signal = signal;
  const response = await fetcher(url, init);
  if (!response.ok) {
    throw httpError("", response.status);
  }
  return (await response.json()) as T;
}

export function geocodeLanguage(query: string): "zh" | "en" {
  return /[\u3400-\u9fff]/.test(query) ? "zh" : "en";
}

function toPlace(candidate: GeoResult, fallbackName: string): WeatherPlace | null {
  if (typeof candidate.latitude !== "number" || typeof candidate.longitude !== "number") {
    return null;
  }
  return {
    id: coordsId(candidate.latitude, candidate.longitude),
    name: String(candidate.name ?? fallbackName),
    region: String(candidate.admin1 ?? ""),
    country: String(candidate.country ?? ""),
    countryCode: typeof candidate.country_code === "string" ? candidate.country_code : undefined,
    latitude: candidate.latitude,
    longitude: candidate.longitude,
    timezone: typeof candidate.timezone === "string" ? candidate.timezone : undefined,
  };
}

export async function searchPlaces(cityInput: string, fetcher: HttpFetch = defaultFetch): Promise<WeatherPlace[]> {
  const trimmed = cityInput.trim();
  if (!trimmed) return [];
  const parts = trimmed.split(/[,，]/, 2);
  const queryName = parts[0].trim();
  if (!queryName) return [];
  const hint = parts.length > 1 ? parts[1].trim().toLowerCase() : "";

  const url = new URL("https://geocoding-api.open-meteo.com/v1/search");
  url.searchParams.set("count", "10");
  url.searchParams.set("format", "json");
  url.searchParams.set("language", geocodeLanguage(queryName));
  url.searchParams.set("name", queryName);

  const data = await getJson<{ results?: GeoResult[] }>(url, fetcher);
  const results = Array.isArray(data.results) ? data.results.filter(Boolean) : [];
  if (results.length === 0) return [];

  const scored = results.map((candidate, index) => {
    let matched = false;
    if (hint) {
      const hay = [candidate.admin1, candidate.admin2, candidate.country, candidate.country_code]
        .filter((item): item is string => typeof item === "string" && item.length > 0)
        .map((item) => item.toLowerCase());
      matched = hay.some((item) => item.includes(hint));
    }
    return { candidate, matched, index };
  });

  if (hint && scored.some((item) => item.matched)) {
    scored.sort((a, b) => Number(b.matched) - Number(a.matched) || a.index - b.index);
  }

  const seen = new Set<string>();
  const places: WeatherPlace[] = [];
  for (const { candidate } of scored) {
    const place = toPlace(candidate, queryName);
    if (!place || !place.id || seen.has(place.id)) continue;
    seen.add(place.id);
    places.push(place);
    if (places.length >= 8) break;
  }
  return places;
}

export async function findPlace(cityInput: string, fetcher: HttpFetch = defaultFetch): Promise<WeatherPlace | null> {
  const places = await searchPlaces(cityInput, fetcher);
  return places[0] ?? null;
}

function selectAfter(times: string[], from: string): number {
  for (let i = 0; i < times.length; i += 1) {
    if (times[i] >= from) return i;
  }
  return times.length;
}

function finite(val: unknown): number | undefined {
  return typeof val === "number" && Number.isFinite(val) ? val : undefined;
}

function optNumber(list: Array<number | null> | undefined, index: number): number | undefined {
  return finite(list?.[index]);
}

export async function fetchOpenMeteo(
  place: WeatherPlace,
  units: TemperatureUnit,
  model: "best_match" | "cma_grapes_global" = "best_match",
  fetcher: HttpFetch = defaultFetch,
  days: number = FORECAST_DAYS,
): Promise<WeatherForecast> {
  const forecastDays = Math.max(1, Math.min(16, Math.round(days)));
  const url = new URL("https://api.open-meteo.com/v1/forecast");
  url.searchParams.set("timezone", "auto");
  url.searchParams.set("forecast_days", String(forecastDays));
  url.searchParams.set("forecast_minutely_15", "8");
  url.searchParams.set("latitude", String(place.latitude));
  url.searchParams.set("longitude", String(place.longitude));
  url.searchParams.set("temperature_unit", units);
  url.searchParams.set("wind_speed_unit", "kmh");
  if (model !== "best_match") {
    url.searchParams.set("models", model);
  }
  url.searchParams.set(
    "current",
    "temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m,precipitation",
  );
  url.searchParams.set("hourly", "temperature_2m,precipitation_probability,weather_code,is_day,wind_speed_10m,uv_index");
  url.searchParams.set(
    "daily",
    "weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset,uv_index_max",
  );
  url.searchParams.set("minutely_15", "precipitation");

  const raw = await getJson<ForecastResponse>(url, fetcher);
  const now = String(raw.current?.time ?? "");
  const hourStart = now.length >= 13 ? `${now.slice(0, 13)}:00` : now;

  const hTimes = raw.hourly?.time ?? [];
  const firstHour = selectAfter(hTimes, hourStart);
  const hourly: WeatherHour[] = [];
  for (let i = firstHour; i < hTimes.length && hourly.length < 24; i += 1) {
    const temp = optNumber(raw.hourly?.temperature_2m, i);
    const code = optNumber(raw.hourly?.weather_code, i);
    if (temp === undefined || code === undefined) continue;
    const wind = optNumber(raw.hourly?.wind_speed_10m, i);
    const uv = optNumber(raw.hourly?.uv_index, i);
    hourly.push({
      time: String(hTimes[i]),
      temp,
      pop: optNumber(raw.hourly?.precipitation_probability, i) ?? 0,
      code,
      day: optNumber(raw.hourly?.is_day, i) ?? 1,
      ...(wind !== undefined ? { wind } : {}),
      ...(uv !== undefined ? { uv } : {}),
    });
  }

  const dTimes = raw.daily?.time ?? [];
  const daily: WeatherDay[] = [];
  for (let i = 0; i < dTimes.length; i += 1) {
    const code = optNumber(raw.daily?.weather_code, i);
    const max = optNumber(raw.daily?.temperature_2m_max, i);
    const min = optNumber(raw.daily?.temperature_2m_min, i);
    if (code === undefined || max === undefined || min === undefined) continue;
    const sunrise = raw.daily?.sunrise?.[i];
    const sunset = raw.daily?.sunset?.[i];
    const uvMax = optNumber(raw.daily?.uv_index_max, i);
    daily.push({
      date: String(dTimes[i]),
      code,
      max,
      min,
      pop: optNumber(raw.daily?.precipitation_probability_max, i) ?? 0,
      ...(typeof sunrise === "string" ? { sunrise } : {}),
      ...(typeof sunset === "string" ? { sunset } : {}),
      ...(uvMax !== undefined ? { uvMax } : {}),
    });
  }

  const mTimes = raw.minutely_15?.time ?? [];
  const firstSoon = selectAfter(mTimes, now);
  const soon = [];
  for (let i = firstSoon; i < Math.min(firstSoon + 8, mTimes.length); i += 1) {
    const mm = optNumber(raw.minutely_15?.precipitation, i);
    if (mm === undefined) continue;
    soon.push({ time: String(mTimes[i]), mm });
  }

  const currentUv = hourly[0]?.uv;
  const temp = finite(raw.current?.temperature_2m);
  const code = finite(raw.current?.weather_code) ?? hourly[0]?.code;
  if (temp === undefined || code === undefined) {
    throw new Error("No current weather data");
  }

  return {
    now,
    ...(typeof raw.timezone === "string" && raw.timezone ? { timezone: raw.timezone } : {}),
    ...(typeof raw.utc_offset_seconds === "number" && Number.isFinite(raw.utc_offset_seconds)
      ? { utcOffsetSeconds: raw.utc_offset_seconds }
      : {}),
    current: {
      temp,
      feels: finite(raw.current?.apparent_temperature) ?? temp,
      humidity: Number(raw.current?.relative_humidity_2m ?? 0),
      wind: Number(raw.current?.wind_speed_10m ?? 0),
      code,
      day: finite(raw.current?.is_day) ?? hourly[0]?.day ?? 1,
      mm: Number(raw.current?.precipitation ?? 0),
      ...(currentUv !== undefined ? { uv: currentUv } : {}),
    },
    hourly,
    daily,
    soon,
  };
}

export function fillForecastGaps(primary: WeatherForecast, aux: WeatherForecast): WeatherForecast {
  const auxDays = new Map(aux.daily.map((day) => [day.date, day]));
  const ownDates = new Set(primary.daily.map((day) => day.date));
  const today = primary.daily[0]?.date ?? aux.daily[0]?.date ?? "";
  const daily = [
    ...primary.daily.map((day) => {
      const extra = auxDays.get(day.date);
      if (!extra) return day;
      return {
        ...day,
        pop: day.pop || extra.pop,
        ...(day.uvMax === undefined && extra.uvMax !== undefined ? { uvMax: extra.uvMax } : {}),
        ...(day.sunrise === undefined && extra.sunrise !== undefined ? { sunrise: extra.sunrise } : {}),
        ...(day.sunset === undefined && extra.sunset !== undefined ? { sunset: extra.sunset } : {}),
      };
    }),
    ...aux.daily.filter((day) => !ownDates.has(day.date) && day.date >= today),
  ].sort((a, b) => a.date.localeCompare(b.date));

  const auxHours = new Map(aux.hourly.map((hour) => [hour.time, hour]));
  const lastOwn = primary.hourly[primary.hourly.length - 1]?.time ?? "";
  const hourly = [
    ...primary.hourly.map((hour) => {
      const extra = auxHours.get(hour.time);
      if (!extra) return hour;
      return {
        ...hour,
        pop: hour.pop || extra.pop,
        ...(hour.uv === undefined && extra.uv !== undefined ? { uv: extra.uv } : {}),
      };
    }),
    ...aux.hourly.filter((hour) => hour.time > lastOwn),
  ].slice(0, 24);

  const currentUv = primary.current.uv ?? hourly[0]?.uv;
  return {
    ...primary,
    current: { ...primary.current, ...(currentUv !== undefined ? { uv: currentUv } : {}) },
    hourly,
    daily,
    soon: primary.soon.length > 0 ? primary.soon : aux.soon,
  };
}

export async function fetchOpenMeteoCma(
  place: WeatherPlace,
  units: TemperatureUnit,
  fetcher: HttpFetch = defaultFetch,
  days: number = FORECAST_DAYS,
): Promise<WeatherForecast> {
  const cma = await fetchOpenMeteo(place, units, "cma_grapes_global", fetcher, days);
  if (cma.daily.length >= days && cma.hourly.length >= 24) return cma;
  try {
    const aux = await fetchOpenMeteo(place, units, "best_match", fetcher, days);
    return fillForecastGaps(cma, aux);
  } catch {
    return cma;
  }
}

export async function fetchForecast(
  place: WeatherPlace,
  units: TemperatureUnit,
  fetcher: HttpFetch = defaultFetch,
  days: number = FORECAST_DAYS,
): Promise<WeatherForecast> {
  return fetchOpenMeteo(place, units, "best_match", fetcher, days);
}

export async function fetchAirQuality(
  place: WeatherPlace,
  fetcher: HttpFetch = defaultFetch,
): Promise<WeatherAirQuality | null> {
  const url = new URL("https://air-quality-api.open-meteo.com/v1/air-quality");
  url.searchParams.set("timezone", "auto");
  url.searchParams.set("latitude", String(place.latitude));
  url.searchParams.set("longitude", String(place.longitude));
  url.searchParams.set("current", "us_aqi,pm2_5,pm10");

  const raw = await getJson<AirQualityResponse>(url, fetcher);
  const usAqi = raw.current?.us_aqi;
  if (typeof usAqi !== "number" || !Number.isFinite(usAqi)) return null;
  const pm25 = typeof raw.current?.pm2_5 === "number" && Number.isFinite(raw.current.pm2_5) ? raw.current.pm2_5 : null;
  const pm10 = typeof raw.current?.pm10 === "number" && Number.isFinite(raw.current.pm10) ? raw.current.pm10 : null;
  return {
    usAqi: Math.round(usAqi),
    pm25,
    pm10,
    time: String(raw.current?.time ?? ""),
  };
}
