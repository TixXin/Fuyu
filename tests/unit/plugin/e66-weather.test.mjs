import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, afterEach, test } from "node:test";
import { fileURLToPath } from "node:url";
import { commandsV1 } from "../../../packages/plugin-base/src/services.mjs";
import { createTestHost } from "../../../packages/plugin-base/src/testing/index.mjs";
import { build, check } from "../../../packages/plugin-cli/src/index.mjs";
import {
  CONFIG_VERSION,
  DEFAULT_CONFIG,
  configFromStored,
  normalizeConfig,
} from "../../../plugins/v3/official/weather/src/config.ts";
import { beaufort, formatClock, formatWind, inQuietHours, minutesBetween, weekdayOf } from "../../../plugins/v3/official/weather/src/format.ts";
import { apply } from "../../../plugins/v3/official/weather/src/host.ts";
import { geocodeLanguage } from "../../../plugins/v3/official/weather/src/openMeteo.ts";
import { rainDecision } from "../../../plugins/v3/official/weather/src/rain.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/weather", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-e66-weather-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const at = (hh, mm = 0) => new Date(2026, 10, 19, hh, mm).getTime();

const realFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = realFetch;
});

function fakeContext(label, settings) {
  const dataDir = join(scratch, label);
  mkdirSync(dataDir, { recursive: true });
  const handlers = new Map();
  const ctx = {
    dataDir,
    clients: { handle: (method, fn) => handlers.set(method, fn), publish: () => {} },
    commands: { register: () => {} },
    services: { get: () => ({ notify: async () => ({ shown: true }) }) },
    setInterval: () => async () => {},
  };
  if (settings) ctx.settings = settings;
  return { ctx, call: (method, params) => handlers.get(method)(params) };
}

function forecast(over = {}) {
  return {
    now: "2026-11-19T14:00",
    current: { temp: 18, feels: 17, humidity: 62, wind: 11, code: 2, day: 1, mm: 0 },
    hourly: Array.from({ length: 24 }, (_, i) => ({
      time: `2026-11-19T${String((14 + i) % 24).padStart(2, "0")}:00`,
      temp: 18,
      pop: 10,
      code: 2,
      day: 1,
    })),
    daily: [{ date: "2026-11-19", code: 2, max: 19, min: 12, pop: 10 }],
    soon: [],
    ...over,
  };
}

test("E66.9 weather config: new installs start quiet, v1 and v2 data migrate cleanly", () => {
  assert.deepEqual(configFromStored(null), DEFAULT_CONFIG);
  assert.equal(DEFAULT_CONFIG.showOnBar, false);
  assert.equal(DEFAULT_CONFIG.rainAlert, false);
  assert.equal(DEFAULT_CONFIG.extremeAlert, false);
  assert.equal(DEFAULT_CONFIG.showSunUv, false);
  assert.equal(DEFAULT_CONFIG.showAqi, false);
  assert.equal(DEFAULT_CONFIG.barStyle, "icon");
  assert.deepEqual(
    [DEFAULT_CONFIG.showFeels, DEFAULT_CONFIG.showPop, DEFAULT_CONFIG.showHumidity, DEFAULT_CONFIG.showWind],
    [true, true, false, false],
  );
  assert.deepEqual(
    [DEFAULT_CONFIG.hours, DEFAULT_CONFIG.forecastDays, DEFAULT_CONFIG.windUnit, DEFAULT_CONFIG.timeFormat, DEFAULT_CONFIG.rainLeadMinutes],
    [6, 7, "kmh", "system", 60],
  );

  const saved = configFromStored({ city: "Hangzhou", units: "fahrenheit", showOnBar: true, rainAlert: false, refreshMinutes: 60, locale: "en" });
  assert.deepEqual([saved.city, saved.units, saved.showOnBar, saved.rainAlert, saved.refreshMinutes], ["Hangzhou", "fahrenheit", true, false, 60]);
  assert.equal(saved.cities.length, 1);
  assert.equal(saved.cities[0].name, "Hangzhou");
  assert.equal(saved.hours, 6);
  assert.equal(saved.version, CONFIG_VERSION);

  const legacyNoCity = configFromStored({ city: "", units: "celsius", showOnBar: true, rainAlert: true, refreshMinutes: 30, locale: "en" });
  assert.deepEqual([legacyNoCity.showOnBar, legacyNoCity.rainAlert, legacyNoCity.cities.length], [false, false, 0]);

  const v2 = configFromStored({ version: 2, city: "", showOnBar: true, rainAlert: true });
  assert.deepEqual([v2.showOnBar, v2.rainAlert, v2.extremeAlert, v2.showAqi], [true, true, false, false]);

  const clamped = normalizeConfig({ hours: 9, forecastDays: 10, windUnit: "knots", refreshMinutes: 5, quietStart: "25:00", quietEnd: "6:30", barStyle: "text" });
  assert.deepEqual([clamped.hours, clamped.forecastDays, clamped.windUnit, clamped.refreshMinutes, clamped.quietStart, clamped.quietEnd, clamped.barStyle], [6, 7, "kmh", 30, "22:00", "06:30", "text"]);
  assert.equal(normalizeConfig({ forecastDays: 15 }).forecastDays, 15);
});

test("E66.9 weather display: wind units, clock, weekdays, quiet hours", () => {
  assert.equal(formatWind(18, "kmh", true), "18 km/h");
  assert.equal(formatWind(18, "ms", true), "5.0 m/s");
  assert.equal(formatWind(16.1, "mph", false), "10 mph");
  assert.equal(formatWind(25, "bft", true), "4 级");
  assert.equal(formatWind(25, "bft", false), "Force 4");
  assert.deepEqual([beaufort(0), beaufort(1), beaufort(118), beaufort(200)], [0, 1, 12, 12]);
  assert.equal(formatWind(Number.NaN, "kmh", true), "—");

  assert.equal(formatClock("14:30", false, true), "14:30");
  assert.equal(formatClock("14:30", true, false), "2:30 PM");
  assert.equal(formatClock("00:05", true, true), "上午12:05");

  assert.equal(weekdayOf("2026-11-20"), 5);
  assert.equal(weekdayOf("bad"), -1);
  assert.equal(minutesBetween("2026-11-19T23:30", "2026-11-20T00:15"), 45);

  assert.equal(inQuietHours(at(23), "22:00", "07:00"), true);
  assert.equal(inQuietHours(at(6, 59), "22:00", "07:00"), true);
  assert.equal(inQuietHours(at(7), "22:00", "07:00"), false);
  assert.equal(inQuietHours(at(13), "12:00", "14:00"), true);
  assert.equal(inQuietHours(at(13), "12:00", "12:00"), false);

  assert.equal(geocodeLanguage("杭州"), "zh");
  assert.equal(geocodeLanguage("London"), "en");
});

test("E66.9 rain alert: lead time, quiet hours, cool-down", () => {
  const config = { ...DEFAULT_CONFIG, rainAlert: true };
  const wet = forecast({ soon: [{ time: "2026-11-19T14:15", mm: 0 }, { time: "2026-11-19T15:30", mm: 0.4 }] });
  assert.deepEqual(rainDecision(wet, { ...config, rainAlert: false }, at(14)), { kind: "none" });
  assert.deepEqual(rainDecision(wet, config, at(14)), { kind: "none" });
  assert.deepEqual(rainDecision(wet, { ...config, rainLeadMinutes: 120 }, at(14)), { kind: "alert", time: "2026-11-19T15:30" });
  assert.deepEqual(rainDecision(wet, { ...config, rainLeadMinutes: 120 }, at(14), at(15)), { kind: "none" });
  assert.deepEqual(rainDecision(wet, { ...config, rainLeadMinutes: 120, quietHours: true, quietStart: "13:00", quietEnd: "16:00" }, at(14)), { kind: "none" });
  const raining = forecast({ current: { ...wet.current, mm: 1 }, soon: wet.soon });
  assert.deepEqual(rainDecision(raining, config, at(14)), { kind: "raining" });
});

test("E66.9 weather host: built 1.10.4 runs in the test host with v1 config migration and refresh command", async (t) => {
  const market = await check(PLUGIN_DIR, { official: true, allowExperimental: false });
  assert.deepEqual(market.errors.filter((item) => item.code === "experimental" || item.path === "fuyu.experimental"), [], "ui/v1 graduated, so nothing keeps the market from taking it");
  const built = await build(PLUGIN_DIR, { official: true, allowExperimental: true, outDir: join(scratch, "built") });
  assert.equal(built.manifest.version, "1.10.4");
  assert.equal(built.manifest.fuyu.kind, "hybrid");
  assert.deepEqual(built.manifest.fuyu.surfaces, ["macos-widget"]);
  assert.ok(built.manifest.fuyu.provides.includes("fuyu.weather/v1"));
  assert.deepEqual(built.manifest.fuyu.experimental ?? [], []);
  assert.deepEqual(built.manifest.fuyu.commands.map((item) => item.id), ["refresh"]);
  assert.ok(built.manifest.fuyu.slots.includes("island.widget/v1"));
  assert.ok(built.manifest.fuyu.network.includes("air-quality-api.open-meteo.com"));
  assert.ok(built.manifest.fuyu.network.includes("ipwho.is"));
  assert.ok(built.manifest.fuyu.network.includes("get.geojs.io"));
  assert.equal(built.manifest.description, built.manifest.fuyu.description.en);

  const place = { name: "Hangzhou", region: "Zhejiang", country: "China", latitude: 30.29, longitude: 120.16 };
  const host = await createTestHost({
    plugin: built.outDir,
    data: {
      "config.json": { city: "Hangzhou", units: "celsius", showOnBar: true, rainAlert: false, refreshMinutes: 60, locale: "zh-CN" },
      "cache.json": { city: "Hangzhou", units: "celsius", locale: "zh-CN", place, forecast: forecast(), fetchedAt: Date.now() },
    },
  });
  t.after(() => host.stop());
  host.expectStatus("running");
  const call = (method, params) => host.call(method, params);
  const setupMark = () => host.status().setup;
  assert.equal(setupMark(), undefined, "a saved city leaves nothing to set up");

  const first = await call("getState");
  assert.deepEqual([first.config.showOnBar, first.config.rainAlert, first.config.refreshMinutes], [true, false, 60]);
  assert.equal(first.place.name, "Hangzhou");
  assert.equal(first.primaryPlace.name, "Hangzhou");
  assert.equal(first.forecast.hourly.length, 24);
  assert.deepEqual(host.fetch.requests, [], "a fresh cache is shown without asking the network");

  const next = await call("setConfig", { windUnit: "bft", hours: 12, showHumidity: true });
  assert.deepEqual([next.config.windUnit, next.config.hours, next.config.showHumidity, next.config.showOnBar], ["bft", 12, true, true]);
  assert.ok(next.forecast);
  const saved = host.readJson("config.json");
  assert.deepEqual([saved.version, saved.windUnit, saved.showOnBar, saved.city], [CONFIG_VERSION, "bft", true, "Hangzhou"]);
  assert.equal("locale" in saved, false);

  const own = (await host.ctx.services.get(commandsV1).list()).items.filter((item) => item.pluginId === "@fuyu/weather");
  assert.deepEqual(own.map((item) => [item.id, item.active]), [["refresh", true]]);
  assert.equal(own[0].title["zh-CN"], "立即刷新天气");

  const cleared = await call("setConfig", { city: "" });
  assert.equal(cleared.forecast, null);
  assert.equal(cleared.problem, null);
  assert.deepEqual(setupMark(), { hint: { "zh-CN": "选一个城市", en: "Pick a city" } }, "without a city Fuyu is told a setting is missing");
});

test("weather host: tolerates older Fuyu without ctx.settings or ctx.http", async () => {
  globalThis.fetch = async () => {
    throw new Error("offline");
  };

  const reports = [];
  const { ctx, call } = fakeContext("setup", { setup: async (state) => void reports.push(state) });
  apply(ctx);
  assert.equal(reports.at(-1).needed, false, "fresh install starts with a sample city");

  const set = await call("setConfig", { city: "杭州" });
  assert.equal(set.config.city, "杭州");
  assert.equal(Boolean(set.config.sample), false);
  assert.equal(reports.at(-1).needed, false, "with a city nothing is missing");

  await call("setConfig", { city: "" });
  assert.equal(reports.at(-1).needed, true, "clearing the city asks for one again");

  const old = fakeContext("setup-old-fuyu");
  assert.doesNotThrow(() => apply(old.ctx), "a Fuyu without ctx.settings still starts the plugin");
  assert.equal((await old.call("setConfig", { city: "杭州" })).config.city, "杭州");

  const failing = fakeContext("setup-failing", { setup: () => Promise.reject(new Error("not-ready")) });
  assert.doesNotThrow(() => apply(failing.ctx));
  assert.equal((await failing.call("setConfig", { city: "杭州" })).config.city, "杭州");
  await new Promise((resolve) => setImmediate(resolve));
});

test("weather host: concurrent refreshes do not emit duplicate rain alerts", async () => {
  const now = new Date();
  const iso = (offsetMin) => {
    const d = new Date(now.getTime() + offsetMin * 60_000);
    const pad = (n) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
  };
  const payload = {
    current: { time: iso(0), temperature_2m: 18, apparent_temperature: 17, relative_humidity_2m: 62, wind_speed_10m: 10, weather_code: 2, is_day: 1, precipitation: 0 },
    hourly: {
      time: [iso(0), iso(60)],
      temperature_2m: [18, 17],
      precipitation_probability: [20, 80],
      weather_code: [2, 61],
      is_day: [1, 1],
      wind_speed_10m: [10, 12],
    },
    daily: {
      time: [iso(0).slice(0, 10)],
      weather_code: [61],
      temperature_2m_max: [20],
      temperature_2m_min: [12],
      precipitation_probability_max: [80],
    },
    minutely_15: {
      time: [iso(15), iso(30)],
      precipitation: [0, 0.6],
    },
  };
  let markEntered;
  const entered = new Promise((resolve) => {
    markEntered = resolve;
  });
  let releaseFirst;
  const firstGate = new Promise((resolve) => {
    releaseFirst = resolve;
  });
  const sent = [];
  const dataDir = join(scratch, "concurrent-rain");
  mkdirSync(dataDir, { recursive: true });
  const handlers = new Map();
  const ctx = {
    dataDir,
    clients: { handle: (method, fn) => handlers.set(method, fn), publish: () => {} },
    commands: { register: () => {} },
    http: { fetch: async () => new Response(JSON.stringify(payload), { status: 200, headers: { "content-type": "application/json" } }) },
    services: {
      get: () => ({
        notify: async (notice) => {
          sent.push(notice);
          if (sent.length === 1) {
            markEntered();
            await firstGate;
          }
          return { shown: true };
        },
      }),
    },
    setInterval: () => async () => {},
  };
  writeFileSync(join(dataDir, "config.json"), JSON.stringify({
    version: CONFIG_VERSION,
    cities: [],
    activeCityId: "",
    sample: false,
    weatherSource: "open-meteo",
    rainAlert: true,
    rainLeadMinutes: 60,
    quietHours: false,
  }));
  apply(ctx);
  const place = { name: "杭州", region: "浙江", country: "中国", latitude: 30.29, longitude: 120.16 };
  const first = handlers.get("addCity")({ place });
  await Promise.race([entered, first]);
  assert.equal(sent.length, 1);
  await handlers.get("refresh")();
  releaseFirst();
  await first;
  assert.equal(sent.length, 1);
});
