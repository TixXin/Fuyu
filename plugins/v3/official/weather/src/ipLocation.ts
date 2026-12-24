import type { HttpFetch } from "@fuyu/plugin-base";
import { coordsId } from "./config.ts";
import { within } from "./deadline.ts";
import { SourcesFailed, failureOf, httpError } from "./failures.ts";
import type { FetchFailure, WeatherPlace } from "./types.ts";

const USER_AGENT = "FuyuWeather/1.7 (fuyu-desktop)";
const LOCATE_LIMIT_MS = 3_500;

export const IP_LOCATION_HOSTS = ["ipwho.is", "get.geojs.io"] as const;

interface IpWhoResponse {
  success?: boolean;
  message?: string;
  city?: string;
  region?: string;
  country?: string;
  country_code?: string;
  latitude?: number | string;
  longitude?: number | string;
  timezone?: string | { id?: string };
}

interface GeoJsResponse {
  city?: string;
  region?: string;
  country?: string;
  country_code?: string;
  latitude?: number | string;
  longitude?: number | string;
  timezone?: string;
}

const defaultFetch: HttpFetch = (input, init) => fetch(input, init);

function fetchJson<T>(url: URL, fetcher: HttpFetch): Promise<T> {
  return within(LOCATE_LIMIT_MS, async (signal) => {
    const response = await fetcher(url, { headers: { Accept: "application/json", "User-Agent": USER_AGENT }, signal });
    if (!response.ok) throw httpError("", response.status);
    return (await response.json()) as T;
  });
}

function parseCoord(value: unknown, min: number, max: number): number | null {
  const num = typeof value === "number" ? value : typeof value === "string" && value.trim() ? Number(value) : Number.NaN;
  return Number.isFinite(num) && num >= min && num <= max ? num : null;
}

function cleanText(value: unknown): string {
  return typeof value === "string" ? value.trim() : "";
}

function buildPlace(raw: {
  city?: unknown;
  region?: unknown;
  country?: unknown;
  countryCode?: unknown;
  latitude?: unknown;
  longitude?: unknown;
  timezone?: unknown;
}): WeatherPlace | null {
  const latitude = parseCoord(raw.latitude, -90, 90);
  const longitude = parseCoord(raw.longitude, -180, 180);
  if (latitude === null || longitude === null) return null;
  const city = cleanText(raw.city);
  const region = cleanText(raw.region);
  const country = cleanText(raw.country);
  const name = city || region || country;
  if (!name) return null;
  const countryCode = cleanText(raw.countryCode).toUpperCase() || undefined;
  const timezone = cleanText(raw.timezone) || undefined;
  return {
    id: coordsId(latitude, longitude),
    name,
    region: region === name ? "" : region,
    country: country === name ? "" : country,
    ...(countryCode ? { countryCode } : {}),
    latitude,
    longitude,
    ...(timezone ? { timezone } : {}),
  };
}

async function locateViaIpWho(fetcher: HttpFetch): Promise<WeatherPlace> {
  const data = await fetchJson<IpWhoResponse>(new URL("https://ipwho.is/"), fetcher);
  if (data.success === false) {
    throw new Error(cleanText(data.message) || "ipwho.is lookup failed");
  }
  const timezone = typeof data.timezone === "string" ? data.timezone : data.timezone?.id;
  const place = buildPlace({
    city: data.city,
    region: data.region,
    country: data.country,
    countryCode: data.country_code,
    latitude: data.latitude,
    longitude: data.longitude,
    timezone,
  });
  if (!place) throw new Error("ipwho.is returned incomplete location");
  return place;
}

async function locateViaGeoJs(fetcher: HttpFetch): Promise<WeatherPlace> {
  const data = await fetchJson<GeoJsResponse>(new URL("https://get.geojs.io/v1/ip/geo.json"), fetcher);
  const place = buildPlace({
    city: data.city,
    region: data.region,
    country: data.country,
    countryCode: data.country_code,
    latitude: data.latitude,
    longitude: data.longitude,
    timezone: data.timezone,
  });
  if (!place) throw new Error("get.geojs.io returned incomplete location");
  return place;
}

export async function locateCurrentCity(fetcher: HttpFetch = defaultFetch): Promise<WeatherPlace> {
  const failures: FetchFailure[] = [];
  let message = "IP location unavailable";
  for (const [host, locate] of [[IP_LOCATION_HOSTS[0], locateViaIpWho], [IP_LOCATION_HOSTS[1], locateViaGeoJs]] as const) {
    try {
      return await locate(fetcher);
    } catch (error) {
      if (failures.length === 0 && error instanceof Error) message = error.message;
      failures.push(failureOf(host, error));
    }
  }
  throw new SourcesFailed(message, failures);
}
