import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, afterEach, test } from "node:test";
import { CONFIG_VERSION, DEFAULT_CONFIG } from "../../../plugins/v3/official/weather/src/config.ts";
import { apply } from "../../../plugins/v3/official/weather/src/host.ts";
import { fetchWttr } from "../../../plugins/v3/official/weather/src/providerWttr.ts";
import { rainDecision } from "../../../plugins/v3/official/weather/src/rain.ts";
import { fetchWeatherWithFallback } from "../../../plugins/v3/official/weather/src/sources.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-weather-timeline-"));
const realNow = Date.now;
after(() => rmSync(scratch, { recursive: true, force: true }));
afterEach(() => {
  Date.now = realNow;
});

const chengdu = { id: "30.6600,104.0600", name: "成都", region: "四川", country: "中国", countryCode: "CN", latitude: 30.66, longitude: 104.06 };
const zhenyuan = { id: "27.0493,108.4272", name: "镇远", region: "贵州省", country: "中国", countryCode: "CN", latitude: 27.0493, longitude: 108.4272, timezone: "Asia/Shanghai" };
const hours = (date, from, to) => Array.from({ length: to - from }, (_, i) => `${date}T${String(from + i).padStart(2, "0")}:00`);

function openMeteoBody({ now, hourly, daily, soon = [] }) {
  return {
    current: { time: now, temperature_2m: 18, apparent_temperature: 17, relative_humidity_2m: 62, wind_speed_10m: 10, weather_code: 2, is_day: 1, precipitation: 0 },
    hourly: {
      time: hourly,
      temperature_2m: hourly.map(() => 18),
      precipitation_probability: hourly.map(() => 20),
      weather_code: hourly.map(() => 2),
      is_day: hourly.map(() => 1),
      wind_speed_10m: hourly.map(() => 10),
    },
    daily: {
      time: daily,
      weather_code: daily.map(() => 2),
      temperature_2m_max: daily.map(() => 20),
      temperature_2m_min: daily.map(() => 12),
      precipitation_probability_max: daily.map(() => 20),
    },
    minutely_15: { time: soon.map(([time]) => time), precipitation: soon.map(([, mm]) => mm) },
  };
}

function startHost(label, files, { fetch, notify = async () => ({ shown: true }) }) {
  const dataDir = join(scratch, label);
  mkdirSync(dataDir, { recursive: true });
  for (const [file, value] of Object.entries(files)) writeFileSync(join(dataDir, file), JSON.stringify(value));
  const handlers = new Map();
  apply({
    dataDir,
    clients: { handle: (method, fn) => handlers.set(method, fn), publish: () => {} },
    commands: { register: () => {} },
    http: { fetch },
    services: { get: () => ({ notify }) },
    setInterval: () => async () => {},
  });
  return (method, params) => handlers.get(method)(params);
}

test("wttr.in hours start at the place's own clock, not at the UTC one", async () => {
  const slots = ["0", "300", "600", "900", "1200", "1500", "1800", "2100"].map((time) => ({ time, tempC: "10", chanceofrain: "0", weatherCode: "113" }));
  const body = {
    current_condition: [{ temp_C: "10", weatherCode: "113", localObsDateTime: "2026-11-25 08:12 PM" }],
    weather: [{ date: "2026-11-25", mintempC: "5", maxtempC: "15", hourly: slots }, { date: "2026-11-26", mintempC: "5", maxtempC: "15", hourly: slots }],
  };
  const forecast = await fetchWttr(zhenyuan, "celsius", async () => Response.json(body));
  assert.equal(forecast.now, "2026-11-25T20:12");
  assert.equal(forecast.hourly[0].time, "2026-11-25T21:00");
  assert.equal(forecast.current.day, 0);
});

test("MET Norway times in western China use Beijing time when the place carries no time zone", async () => {
  const body = {
    properties: {
      timeseries: [{
        time: "2026-11-24T16:00:00Z",
        data: { instant: { details: { air_temperature: 9, relative_humidity: 60, wind_speed: 2 } }, next_1_hours: { summary: { symbol_code: "cloudy" }, details: { precipitation_amount: 0 } } },
      }],
    },
  };
  const { forecast } = await fetchWeatherWithFallback(chengdu, "celsius", "metno", false, async () => Response.json(body));
  assert.equal(forecast.now, "2026-11-25T00:00");
  assert.equal(forecast.daily[0].date, "2026-11-25");
});

test("rain minutes borrowed from Open-Meteo are measured from Open-Meteo's clock, not from the older NMC report", async () => {
  const nmc = {
    data: {
      real: { publish_time: "2026-11-25 14:00", weather: { temperature: 12, feelst: 11, humidity: 70, rain: 0, info: "阴" }, wind: { speed: 1 } },
      predict: { detail: [{ date: "2026-11-25", day: { weather: { info: "阴", temperature: "14" } }, night: { weather: { info: "阴", temperature: "8" } }, precipitation: 0 }] },
    },
  };
  const aux = openMeteoBody({
    now: "2026-11-25T14:45",
    hourly: [...hours("2026-11-25", 14, 24), ...hours("2026-11-26", 0, 24)],
    daily: ["2026-11-25", "2026-11-26"],
    soon: [["2026-11-25T15:00", 0], ["2026-11-25T15:15", 0.8]],
  });
  const fetcher = async (url) => {
    const href = String(url);
    if (href.endsWith("/rest/province")) return Response.json([{ code: "AGZ", name: "贵州省" }]);
    if (href.endsWith("/rest/province/AGZ")) return Response.json([{ code: "FqHqg", province: "贵州省", city: "镇远" }]);
    if (href.includes("nmc.cn")) return Response.json(nmc);
    return Response.json(aux);
  };
  const result = await fetchWeatherWithFallback(zhenyuan, "celsius", "auto", true, fetcher, 2);
  assert.equal(result.sourceUsed, "nmc");
  assert.equal(result.forecast.current.temp, 12);
  const config = { ...DEFAULT_CONFIG, rainAlert: true, rainLeadMinutes: 30, quietHours: false };
  assert.deepEqual(rainDecision(result.forecast, config, Date.now()), { kind: "alert", time: "2026-11-25T15:15" });
});

test("an offline forecast kept past midnight starts at today and the current hour", async () => {
  const fetchedAt = Date.parse("2026-11-19T14:00:00Z");
  const cachedForecast = {
    now: "2026-11-19T22:00",
    current: { temp: 18, feels: 17, humidity: 62, wind: 11, code: 2, day: 0, mm: 0 },
    hourly: [...hours("2026-11-19", 22, 24), ...hours("2026-11-20", 0, 22)].map((time) => ({ time, temp: 18, pop: 10, code: 2, day: 1 })),
    daily: ["2026-11-19", "2026-11-20", "2026-11-21"].map((date) => ({ date, code: 2, max: 19, min: 12, pop: 10 })),
    soon: [],
  };
  const files = {
    "config.json": { version: CONFIG_VERSION, cities: [{ ...zhenyuan, query: "镇远" }], activeCityId: zhenyuan.id, sample: false },
    "cache.json": { version: 2, entries: { [zhenyuan.id]: { city: "镇远", units: "celsius", place: zhenyuan, forecast: cachedForecast, fetchedAt } } },
  };
  const fetch = async () => {
    throw new TypeError("fetch failed");
  };
  Date.now = () => fetchedAt + 60_000;
  let state = await startHost("same-evening", files, { fetch })("getState");
  assert.deepEqual([state.forecast.daily[0].date, state.forecast.hourly[0].time], ["2026-11-19", "2026-11-19T22:00"]);

  Date.now = () => fetchedAt + 5 * 3_600_000 + 20 * 60_000;
  state = await startHost("after-midnight", files, { fetch })("getState");
  assert.deepEqual([state.forecast.daily[0].date, state.forecast.hourly[0].time], ["2026-11-20", "2026-11-20T03:00"]);
  assert.equal(state.primaryForecast.daily[0].date, "2026-11-20");

  Date.now = () => fetchedAt + 10 * 86_400_000;
  state = await startHost("days-later", files, { fetch })("getState");
  assert.deepEqual([state.forecast.daily, state.forecast.hourly], [[], []]);
});

test("a rain notice that cannot be shown does not mark fresh weather as offline", async () => {
  const now = new Date();
  const pad = (n) => String(n).padStart(2, "0");
  const iso = (offset) => {
    const d = new Date(now.getTime() + offset * 60_000);
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
  };
  const body = openMeteoBody({ now: iso(0), hourly: [iso(0), iso(60)], daily: [iso(0).slice(0, 10)], soon: [[iso(15), 0.6]] });
  const config = { version: CONFIG_VERSION, cities: [], activeCityId: "", sample: false, weatherSource: "open-meteo", rainAlert: true, rainLeadMinutes: 60, quietHours: false };
  let asked = 0;
  const call = startHost("notice-fails", { "config.json": config }, {
    fetch: async () => Response.json(body),
    notify: async () => {
      asked += 1;
      throw new Error("not-ready");
    },
  });
  const state = await call("addCity", { place: chengdu });
  assert.equal(asked, 1);
  assert.equal(state.forecast.current.temp, 18);
  assert.equal(state.problem, null);
});
