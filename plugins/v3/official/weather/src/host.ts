import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { messagesV1 } from "@fuyu/plugin-services";
import { EXTREME_QUIET_MS, extremeDecision } from "./alerts.ts";
import { MAX_CITIES, normalizeConfig, sampleCityFor, type SavedCity, type WeatherConfig } from "./config.ts";
import { openConfig } from "./configFile.ts";
import { problemFrom } from "./failures.ts";
import { clockOfIso, convertForecastUnits, forecastFrom, formatClock, formatWind, systemUses12Hour, uses12Hour } from "./format.ts";
import { searchPlacesMulti } from "./geocoding.ts";
import { locateCurrentCity } from "./ipLocation.ts";
import { shareOnMacosWidget } from "./macosWidget.ts";
import { shareOnPhone } from "./mobileCard.ts";
import { bindLocale, currentLocale } from "./locale.ts";
import { fetchAirQuality } from "./openMeteo.ts";
import { RAIN_QUIET_MS, RAINING_QUIET_MS, rainDecision } from "./rain.ts";
import { fetchWeatherWithFallback } from "./sources.ts";
import { loadCacheStore, lookupCityCache, placeToSaved, pruneCacheEntries, readJson, savedToPlace, writeJson, type CityCache } from "./store.ts";
import { SETUP_HINT, textFor } from "./text.ts";
import { METHODS, TOPICS, type CityLocation, type CitySearch, type WeatherForecast, type WeatherPlace, type WeatherProblem, type WeatherState } from "./types.ts";
import { registerWeatherService, reportSetup, resolveFetcher } from "./weatherService.ts";

export const name = "@fuyu/weather";
export const inject = { clients: null, commands: null, "messages/v1": null, http: { required: false }, settings: { required: false } };

const CACHE_FILE = "cache.json";
const RETRY_MINUTES = [1, 2, 5, 10];

export function apply(ctx: Context) {
  bindLocale(ctx);
  const messages = ctx.services.get(messagesV1);
  const fetcher = resolveFetcher(ctx);

  const dataDir = ctx.dataDir;
  const file = openConfig(ctx, (next) => {
    config = next;
    start();
  });
  const { edit } = file;
  let config = file.config;
  const store = loadCacheStore(readJson<unknown>(join(dataDir, CACHE_FILE)));
  let loading = false;
  let problem: WeatherProblem | null = null;
  let stopTimer: (() => Promise<void>) | null = null;
  let stopRetry: (() => Promise<void>) | null = null;
  let failures = 0;
  let refreshing: { key: string; done: Promise<WeatherState> } | null = null;
  let disposed = false;
  const markDisposed = () => {
    disposed = true;
  };
  const lifecycle = ctx as unknown as { effect?: (fn: () => () => void) => void; on?: (event: string, fn: () => void) => void };
  if (typeof lifecycle.effect === "function") {
    lifecycle.effect(() => markDisposed);
  } else {
    lifecycle.on?.("dispose", markDisposed);
  }

  const primaryCity = (): SavedCity | null => config.cities[0] ?? null;
  const activeCity = (): SavedCity | null =>
    config.cities.find((item) => item.id === config.activeCityId) ?? primaryCity();

  const viewForecast = (hit: CityCache | null): WeatherForecast | null => {
    if (!hit) return null;
    const converted = forecastFrom(convertForecastUnits(hit.forecast, hit.units, config.units), Date.now() - hit.fetchedAt);
    return converted.daily.length > config.forecastDays
      ? { ...converted, daily: converted.daily.slice(0, config.forecastDays) }
      : converted;
  };

  const snapshot = (): WeatherState => {
    const active = activeCity();
    const primary = primaryCity();
    const activeHit = lookupCityCache(store, active);
    const primaryHit = primary && active && primary.id === active.id ? activeHit : lookupCityCache(store, primary);
    return {
      config,
      activeCityId: active?.id ?? "",
      place: activeHit?.place ?? (active ? savedToPlace(active) : null),
      forecast: viewForecast(activeHit),
      aqi: config.showAqi ? activeHit?.aqi ?? null : null,
      fetchedAt: activeHit?.fetchedAt ?? null,
      primaryPlace: primaryHit?.place ?? (primary ? savedToPlace(primary) : null),
      primaryForecast: viewForecast(primaryHit),
      primaryAqi: config.showAqi ? primaryHit?.aqi ?? null : null,
      sourceUsed: activeHit?.sourceUsed ?? null,
      fallbackFrom: activeHit?.fallbackFrom ?? null,
      loading,
      problem: config.cities.length === 0 ? null : problem,
      updatedAt: Date.now(),
    };
  };

  const publish = () => {
    if (disposed) return;
    const state = snapshot();
    try {
      ctx.clients.publish(TOPICS.state, state);
      weatherService.notifyChanged(state);
      toPhone(state);
      toMacWidget(state);
    } catch {
      return;
    }
  };
  const weatherService = registerWeatherService(ctx, snapshot);
  const toPhone = shareOnPhone(ctx, snapshot);
  const toMacWidget = shareOnMacosWidget(ctx, snapshot);
  const keepConfig = (next: WeatherConfig) => {
    if (!disposed) file.save(next);
    config = next;
  };
  const saveCacheFile = () => {
    if (!disposed) writeJson(dataDir, CACHE_FILE, store);
  };

  const intervalMinutes = () =>
    config.rainAlert || config.extremeAlert ? Math.min(30, config.refreshMinutes) : config.refreshMinutes;

  const isFresh = (city: SavedCity): boolean => {
    const hit = lookupCityCache(store, city);
    if (!hit) return false;
    if (config.showAqi && !hit.aqi && (!hit.aqiFetchedAt || Date.now() - hit.aqiFetchedAt > 10 * 60_000)) {
      return false;
    }
    return Date.now() - hit.fetchedAt < (intervalMinutes() - 1) * 60_000;
  };

  async function maybeNotify(cityId: string, place: WeatherPlace, forecast: WeatherForecast): Promise<void> {
    const entry = store.entries[cityId];
    const primary = primaryCity();
    if (!entry || !primary || primary.id !== cityId) return;

    const copy = textFor(currentLocale());
    const now = Date.now();
    const twelve = uses12Hour(config.timeFormat, systemUses12Hour());

    const rain = rainDecision(forecast, config, now, entry.rainQuietUntil);
    if (rain.kind === "raining") {
      entry.rainQuietUntil = now + RAINING_QUIET_MS;
      saveCacheFile();
    } else if (rain.kind === "alert") {
      entry.rainQuietUntil = now + RAIN_QUIET_MS;
      saveCacheFile();
      await messages.notify({
        source: name,
        pluginId: name,
        title: copy.rainTitle,
        body: copy.rainBody(place.name, formatClock(clockOfIso(rain.time), twelve, copy.isZh)),
        durationMs: 10_000,
      });
    }

    const extreme = extremeDecision(forecast, config, now, entry.extremeQuietUntil);
    if (extreme.kind === "alert") {
      const label = copy.extremeLabels[extreme.hazard];
      const detail =
        extreme.hazard === "highWind" && typeof extreme.windKmh === "number"
          ? formatWind(extreme.windKmh, config.windUnit, copy.isZh)
          : undefined;
      const body = extreme.now
        ? copy.extremeNowBody(place.name, label, detail)
        : copy.extremeSoonBody(place.name, formatClock(clockOfIso(extreme.time), twelve, copy.isZh), label, detail);
      entry.extremeQuietUntil = { ...(entry.extremeQuietUntil ?? {}), [extreme.hazard]: now + EXTREME_QUIET_MS };
      saveCacheFile();
      await messages.notify({
        source: name,
        pluginId: name,
        title: copy.extremeTitle,
        body,
        durationMs: 12_000,
      });
    }
  }

  function hydrateCityMeta(city: SavedCity, place: WeatherPlace, nmcStationId?: string): SavedCity {
    const merged: WeatherPlace = nmcStationId ? { ...place, nmcStationId } : place;
    const needsUpgrade = city.latitude === null || city.longitude === null;
    const needsStation = Boolean(nmcStationId && city.nmcStationId !== nmcStationId);
    if (!needsUpgrade && !needsStation) return city;
    const upgraded = placeToSaved(merged, city.query);
    const oldId = city.id;
    const nextCities = config.cities.map((item) => (item.id === oldId ? upgraded : item));
    const nextActive = config.activeCityId === oldId ? upgraded.id : config.activeCityId;
    config = normalizeConfig({ cities: nextCities, activeCityId: nextActive, sample: config.sample }, config);
    if (oldId !== upgraded.id && store.entries[oldId] && !store.entries[upgraded.id]) {
      store.entries[upgraded.id] = store.entries[oldId];
      delete store.entries[oldId];
    }
    try {
      if (!file.waiting()) keepConfig(config);
    } catch (error) {
      console.warn("[weather] could not save the city's place", error);
    }
    return upgraded;
  }

  async function updateCity(target: SavedCity | null, force: boolean): Promise<WeatherState> {
    if (!target) {
      problem = null;
      loading = false;
      publish();
      return snapshot();
    }
    if (!force && isFresh(target)) {
      publish();
      return snapshot();
    }
    loading = true;
    publish();
    try {
      const existing = lookupCityCache(store, target);
      const knownPlace = savedToPlace(target) ?? existing?.place ?? null;
      const found = knownPlace ?? (await searchPlacesMulti(target.query, fetcher))[0] ?? null;
      if (!found) {
        problem = { kind: "noPlace", city: target.query };
        loading = false;
        return snapshot();
      }
      const result = await fetchWeatherWithFallback(found, config.units, config.weatherSource, config.autoFallback, fetcher, config.forecastDays);
      const resolved = hydrateCityMeta(target, found, result.nmcStationId);
      const place = result.nmcStationId ? { ...found, nmcStationId: result.nmcStationId } : found;
      let aqi = result.nmcAqi ?? existing?.aqi ?? null;
      let aqiFetchedAt = existing?.aqiFetchedAt;
      if (config.showAqi) {
        try {
          const fetchedAqi = await fetchAirQuality(place, fetcher);
          if (fetchedAqi) aqi = fetchedAqi;
          aqiFetchedAt = Date.now();
        } catch {
          aqiFetchedAt = Date.now();
        }
      }
      store.entries[resolved.id] = {
        city: resolved.query,
        units: config.units,
        place,
        forecast: result.forecast,
        sourceUsed: result.sourceUsed,
        fallbackFrom: result.fallbackFrom,
        aqi,
        aqiFetchedAt,
        fetchedAt: Date.now(),
        rainQuietUntil: existing?.rainQuietUntil,
        extremeQuietUntil: existing?.extremeQuietUntil,
      };
      problem = null;
      failures = 0;
      saveCacheFile();
      await maybeNotify(resolved.id, place, result.forecast).catch(() => {});
    } catch (error) {
      problem = problemFrom(error);
      retrySoon();
    } finally {
      loading = false;
      publish();
    }
    return snapshot();
  }

  function cancelRetry() {
    if (stopRetry) void stopRetry();
    stopRetry = null;
  }

  function retrySoon() {
    cancelRetry();
    if (disposed || config.cities.length === 0) return;
    const minutes = RETRY_MINUTES[Math.min(failures, RETRY_MINUTES.length - 1)];
    failures += 1;
    stopRetry = ctx.setInterval(() => {
      cancelRetry();
      void refreshStale();
    }, minutes * 60_000);
  }

  async function refreshStale(): Promise<void> {
    const active = activeCity();
    const primary = primaryCity();
    if (primary && primary.id !== active?.id) await updateCity(primary, false);
    await updateCity(active, false);
  }

  function syncSchedule() {
    if (stopTimer) {
      void stopTimer();
      stopTimer = null;
    }
    if (config.cities.length === 0) return;
    stopTimer = ctx.setInterval(() => {
      void updateCity(primaryCity(), false);
    }, intervalMinutes() * 60_000);
  }

  const reportCity = () => reportSetup(ctx, { needed: config.cities.length === 0, hint: SETUP_HINT });

  function start() {
    syncSchedule();
    reportCity();
    if (config.cities.length > 0) void updateCity(activeCity(), false);
  }

  start();

  async function setConfig(patch: Partial<WeatherConfig> | undefined): Promise<WeatherState> {
    const prev = config;
    keepConfig(normalizeConfig((patch ?? {}) as Record<string, unknown>, config));
    reportCity();

    const prevPrimary = prev.cities[0]?.id ?? "";
    const nextPrimary = config.cities[0]?.id ?? "";
    if (
      config.refreshMinutes !== prev.refreshMinutes ||
      config.rainAlert !== prev.rainAlert ||
      config.extremeAlert !== prev.extremeAlert ||
      nextPrimary !== prevPrimary
    ) {
      syncSchedule();
    }
    if (config.cities.length === 0) {
      problem = null;
      if (pruneCacheEntries(store, config.cities)) saveCacheFile();
      publish();
      return snapshot();
    }
    const target = activeCity();
    const hit = lookupCityCache(store, target);
    const sourceChanged =
      config.weatherSource !== prev.weatherSource || config.autoFallback !== prev.autoFallback;
    const needMoreDays =
      config.forecastDays > prev.forecastDays && (!hit || hit.forecast.daily.length < config.forecastDays);
    if (config.units !== prev.units && hit && !sourceChanged && !needMoreDays) {
      hit.forecast = convertForecastUnits(hit.forecast, hit.units, config.units);
      hit.units = config.units;
      saveCacheFile();
      publish();
      return snapshot();
    }
    const needFetch =
      sourceChanged ||
      needMoreDays ||
      nextPrimary !== prevPrimary ||
      config.activeCityId !== prev.activeCityId ||
      (config.showAqi && !prev.showAqi) ||
      !hit;
    if (needFetch) return updateCity(target, true);
    publish();
    return snapshot();
  }

  async function addCity(place: WeatherPlace | undefined): Promise<WeatherState> {
    if (!place || typeof place.latitude !== "number" || typeof place.longitude !== "number") return snapshot();
    const entry = placeToSaved(place);
    const baseCities = config.sample ? [] : config.cities;
    const existing = baseCities.find((item) => item.id === entry.id);
    if (existing) {
      keepConfig(normalizeConfig({ activeCityId: existing.id, sample: false }, config));
      return updateCity(existing, false);
    }
    if (baseCities.length >= MAX_CITIES) return snapshot();
    keepConfig(normalizeConfig({ cities: [...baseCities, entry], activeCityId: entry.id, sample: false }, config));
    reportCity();
    syncSchedule();
    return updateCity(entry, true);
  }

  async function removeCity(id: string | undefined): Promise<WeatherState> {
    if (!id) return snapshot();
    keepConfig(normalizeConfig({ cities: config.cities.filter((item) => item.id !== id) }, config));
    if (pruneCacheEntries(store, config.cities)) saveCacheFile();
    reportCity();
    syncSchedule();
    if (config.cities.length === 0) {
      problem = null;
      publish();
      return snapshot();
    }
    const target = activeCity();
    if (target && !lookupCityCache(store, target)) return updateCity(target, true);
    publish();
    return snapshot();
  }

  async function setPrimaryCity(id: string | undefined): Promise<WeatherState> {
    if (!id) return snapshot();
    const picked = config.cities.find((item) => item.id === id);
    if (!picked) return snapshot();
    keepConfig(normalizeConfig({ cities: [picked, ...config.cities.filter((item) => item.id !== id)] }, config));
    syncSchedule();
    if (!lookupCityCache(store, picked)) return updateCity(picked, true);
    publish();
    return snapshot();
  }

  async function selectCity(id: string | undefined): Promise<WeatherState> {
    if (!id) return snapshot();
    const picked = config.cities.find((item) => item.id === id);
    if (!picked) return snapshot();
    keepConfig(normalizeConfig({ activeCityId: picked.id }, config));
    if (!isFresh(picked)) return updateCity(picked, false);
    publish();
    return snapshot();
  }

  function refreshAll(): Promise<WeatherState> {
    const key = `${primaryCity()?.id}|${activeCity()?.id}`;
    if (refreshing?.key === key) return refreshing.done;
    const mine = {
      key,
      done: refreshCities().finally(() => {
        if (refreshing === mine) refreshing = null;
      }),
    };
    refreshing = mine;
    return mine.done;
  }

  async function refreshCities(): Promise<WeatherState> {
    const active = activeCity();
    const primary = primaryCity();
    if (primary && active && primary.id !== active.id) await updateCity(primary, true);
    return updateCity(active, true);
  }

  async function restoreSample(): Promise<WeatherState> {
    if (config.cities.length > 0 && !config.sample) return snapshot();
    const city = sampleCityFor(currentLocale() === "zh-CN");
    keepConfig(normalizeConfig({ cities: [city], activeCityId: city.id, sample: true }, config));
    reportCity();
    syncSchedule();
    return updateCity(city, true);
  }

  ctx.clients.handle(METHODS.getState, async () => snapshot());
  edit(METHODS.setConfig, async (params?: Partial<WeatherConfig>) => setConfig(params));
  ctx.clients.handle(METHODS.refresh, async () => refreshAll());
  ctx.clients.handle(METHODS.searchCities, (params?: { query?: string }) =>
    searchPlacesMulti(String(params?.query ?? ""), fetcher).then(
      (results): CitySearch => ({ results, problem: null }),
      (error: unknown): CitySearch => ({ results: [], problem: problemFrom(error) }),
    ));
  ctx.clients.handle(METHODS.locateCity, () =>
    locateCurrentCity(fetcher).then(
      (place): CityLocation => ({ place, problem: null }),
      (error: unknown): CityLocation => ({ place: null, problem: problemFrom(error) }),
    ));
  edit(METHODS.addCity, async (params?: { place?: WeatherPlace }) => addCity(params?.place));
  edit(METHODS.removeCity, async (params?: { id?: string }) => removeCity(params?.id));
  edit(METHODS.setPrimaryCity, async (params?: { id?: string }) => setPrimaryCity(params?.id));
  edit(METHODS.selectCity, async (params?: { id?: string }) => selectCity(params?.id));
  edit(METHODS.restoreSample, async () => restoreSample(), { whole: true });
  ctx.commands.register("refresh", () => refreshAll(), { title: { "zh-CN": "立即刷新天气", en: "Refresh weather now" } });
}
