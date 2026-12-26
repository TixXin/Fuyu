import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useState } from "react";
import { refusalText } from "../../../../../packages/own-data-file/src/refusal.mjs";
import { DEFAULT_CONFIG, type WeatherConfig } from "./config.ts";
import { METHODS, TOPICS, type CityLocation, type CitySearch, type WeatherPlace, type WeatherState } from "./types.ts";

const INITIAL: WeatherState = {
  config: { ...DEFAULT_CONFIG, cities: [] },
  activeCityId: "",
  place: null,
  forecast: null,
  aqi: null,
  fetchedAt: null,
  primaryPlace: null,
  primaryForecast: null,
  primaryAqi: null,
  sourceUsed: null,
  fallbackFrom: null,
  loading: false,
  problem: null,
  updatedAt: 0,
};

function errorText(reason: unknown): string {
  return reason instanceof Error ? reason.message : String(reason);
}

export function useWeather(ctx: Context) {
  const [state, setState] = useState<WeatherState>(INITIAL);
  const [error, setError] = useState<string | null>(null);
  const [refused, setRefused] = useState<string | null>(null);

  const take = useCallback((next: WeatherState) => {
    setState((prev) => (next.updatedAt >= prev.updatedAt ? next : prev));
  }, []);

  useEffect(() => {
    let alive = true;
    let retry: ReturnType<typeof globalThis.setTimeout> | null = null;
    const off = ctx.host.on(TOPICS.state, (next: WeatherState) => {
      setError(null);
      take(next);
    });
    const load = (left: number) => {
      ctx.host.call<WeatherState>(METHODS.getState).then(
        (next) => {
          if (!alive) return;
          setError(null);
          take(next);
        },
        (reason: unknown) => {
          if (!alive) return;
          if (left > 0) {
            // eslint-disable-next-line fuyu/no-unmanaged-timer -- window part has no ctx timers; the effect cleanup clears it
            retry = setTimeout(() => load(left - 1), 2000);
          } else {
            setError(errorText(reason));
          }
        },
      );
    };
    load(5);
    return () => {
      alive = false;
      if (retry !== null) clearTimeout(retry);
      void off();
    };
  }, [ctx, take]);

  const callState = useCallback(
    (method: string, params?: unknown) => {
      setError(null);
      setRefused(null);
      ctx.host.call<WeatherState>(method, params).then(take, (reason: unknown) => {
        const words = refusalText(reason);
        setRefused(words);
        const stillWorking = (reason as { code?: unknown } | null)?.code === "timeout";
        if (!words && !stillWorking) setError(errorText(reason));
        else ctx.host.call<WeatherState>(METHODS.getState).then(take, () => {
          if (!words) setError(errorText(reason));
        });
      });
    },
    [ctx, take],
  );

  const saveConfig = useCallback(
    (patch: Partial<WeatherConfig>) => {
      setState((prev) => ({ ...prev, config: { ...prev.config, ...patch } }));
      callState(METHODS.setConfig, patch);
    },
    [callState],
  );

  const refresh = useCallback(() => callState(METHODS.refresh), [callState]);

  const searchCities = useCallback(async (query: string): Promise<CitySearch> => {
    const res = await ctx.host.call<Partial<CitySearch>>(METHODS.searchCities, { query });
    return { results: Array.isArray(res?.results) ? res.results : [], problem: res?.problem ?? null };
  }, [ctx]);

  const locateCity = useCallback(() => ctx.host.call<CityLocation>(METHODS.locateCity), [ctx]);

  const addCity = useCallback((place: WeatherPlace) => callState(METHODS.addCity, { place }), [callState]);
  const removeCity = useCallback((id: string) => callState(METHODS.removeCity, { id }), [callState]);
  const setPrimaryCity = useCallback((id: string) => callState(METHODS.setPrimaryCity, { id }), [callState]);
  const selectCity = useCallback((id: string) => callState(METHODS.selectCity, { id }), [callState]);
  const restoreSample = useCallback(() => callState(METHODS.restoreSample), [callState]);

  return {
    state,
    error,
    refused,
    saveConfig,
    refresh,
    searchCities,
    locateCity,
    addCity,
    removeCity,
    setPrimaryCity,
    selectCity,
    restoreSample,
  };
}
