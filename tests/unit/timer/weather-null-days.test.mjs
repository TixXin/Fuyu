import assert from "node:assert/strict";
import { test } from "node:test";
import { fetchOpenMeteo } from "../../../plugins/v3/official/weather/src/openMeteo.ts";
import { fetchWeatherWithFallback } from "../../../plugins/v3/official/weather/src/sources.ts";

function jsonResponse(body) {
  return {
    ok: true,
    status: 200,
    statusText: "OK",
    url: "",
    headers: {},
    text: async () => JSON.stringify(body),
    json: async () => body,
    arrayBuffer: async () => new ArrayBuffer(0),
  };
}

const shanghai = {
  id: "31.23,121.47",
  name: "上海",
  region: "上海市",
  country: "中国",
  countryCode: "CN",
  latitude: 31.23,
  longitude: 121.47,
  timezone: "Asia/Shanghai",
};

const DATES = ["2026-12-03", "2026-12-04", "2026-12-05", "2026-12-06", "2026-12-07", "2026-12-08", "2026-12-09"];

function hourTimes(count) {
  const out = [];
  for (let i = 0; i < count; i += 1) {
    const day = DATES[Math.floor(i / 24)];
    out.push(`${day}T${String(i % 24).padStart(2, "0")}:00`);
  }
  return out;
}

function cmaBody() {
  const times = hourTimes(168);
  const filled = (value) => times.map((_, i) => (i < 48 ? value : null));
  const blank = DATES.map((_, i) => (i === 0 ? undefined : null));
  return {
    current: { time: "2026-12-03T18:30", temperature_2m: 13.3, weather_code: 2, is_day: 0 },
    hourly: {
      time: times,
      temperature_2m: filled(14),
      precipitation_probability: times.map(() => null),
      weather_code: filled(2),
      is_day: filled(0),
    },
    daily: {
      time: DATES,
      weather_code: blank.map((v) => (v === undefined ? 2 : v)),
      temperature_2m_max: blank.map((v) => (v === undefined ? 18.9 : v)),
      temperature_2m_min: blank.map((v) => (v === undefined ? 12.5 : v)),
      precipitation_probability_max: DATES.map(() => null),
    },
  };
}

function bestMatchBody() {
  const times = hourTimes(168);
  return {
    current: { time: "2026-12-03T18:30", temperature_2m: 13.1, weather_code: 3, is_day: 0 },
    hourly: {
      time: times,
      temperature_2m: times.map(() => 11),
      precipitation_probability: times.map(() => 40),
      weather_code: times.map(() => 61),
      is_day: times.map(() => 0),
    },
    daily: {
      time: DATES,
      weather_code: DATES.map(() => 61),
      temperature_2m_max: DATES.map(() => 9),
      temperature_2m_min: DATES.map(() => 4),
      precipitation_probability_max: DATES.map(() => 70),
    },
  };
}

function openMeteoFetcher({ bestMatch = true } = {}) {
  return async (url) => {
    const href = String(url);
    if (!href.includes("api.open-meteo.com")) throw new Error(`unexpected ${href}`);
    if (href.includes("models=cma_grapes_global")) return jsonResponse(cmaBody());
    if (!bestMatch) throw new Error("best_match down");
    return jsonResponse(bestMatchBody());
  };
}

test("null daily and hourly values from CMA are dropped instead of becoming 0° and clear sky", async () => {
  const forecast = await fetchOpenMeteo(shanghai, "celsius", "cma_grapes_global", openMeteoFetcher());
  assert.deepEqual(
    forecast.daily.map((d) => [d.date, d.code, d.max, d.min]),
    [["2026-12-03", 2, 18.9, 12.5]],
  );
  assert.ok(forecast.hourly.length > 0);
  assert.ok(forecast.hourly.every((h) => h.temp === 14 && h.code === 2));
  assert.ok(forecast.hourly.every((h) => h.time < "2026-12-05"));
});

test("a null current temperature fails the source instead of showing 0° on the bar", async () => {
  const fetcher = async () => {
    const body = cmaBody();
    body.current.temperature_2m = null;
    return jsonResponse(body);
  };
  await assert.rejects(fetchOpenMeteo(shanghai, "celsius", "cma_grapes_global", fetcher));
});

test("CMA missing days are filled from the default model, keeping CMA's own days", async () => {
  const result = await fetchWeatherWithFallback(shanghai, "celsius", "open-meteo-cma", false, openMeteoFetcher());
  assert.equal(result.sourceUsed, "open-meteo-cma");
  assert.deepEqual(
    result.forecast.daily.map((d) => d.date),
    DATES,
  );
  assert.deepEqual(result.forecast.daily[0], { date: "2026-12-03", code: 2, max: 18.9, min: 12.5, pop: 70 });
  assert.ok(result.forecast.daily.slice(1).every((d) => d.code === 61 && d.max === 9 && d.min === 4));
  assert.equal(result.forecast.current.temp, 13.3);
  assert.equal(result.forecast.hourly.length, 24);
});

test("when the default model is unreachable only the days with data are shown", async () => {
  const result = await fetchWeatherWithFallback(
    shanghai,
    "celsius",
    "open-meteo-cma",
    false,
    openMeteoFetcher({ bestMatch: false }),
  );
  assert.deepEqual(
    result.forecast.daily.map((d) => [d.date, d.max, d.min]),
    [["2026-12-03", 18.9, 12.5]],
  );
  assert.ok(result.forecast.daily.every((d) => d.max !== 0 && d.min !== 0));
});
