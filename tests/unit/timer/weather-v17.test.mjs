import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { coordsId } from "../../../plugins/v3/official/weather/src/config.ts";
import { shortDate, tempDotPosition } from "../../../plugins/v3/official/weather/src/format.ts";
import { apply } from "../../../plugins/v3/official/weather/src/host.ts";
import { locateCurrentCity } from "../../../plugins/v3/official/weather/src/ipLocation.ts";
import { fetchOpenMeteo } from "../../../plugins/v3/official/weather/src/openMeteo.ts";
import { fetchWeatherWithFallback } from "../../../plugins/v3/official/weather/src/sources.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-weather-v17-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function jsonResponse(body, status = 200) {
  return {
    ok: status >= 200 && status < 300,
    status,
    statusText: status === 200 ? "OK" : "Error",
    url: "",
    headers: {},
    text: async () => JSON.stringify(body),
    json: async () => body,
    arrayBuffer: async () => new ArrayBuffer(0),
  };
}

function fakeContext(label, http) {
  const dataDir = join(scratch, label);
  mkdirSync(dataDir, { recursive: true });
  const handlers = new Map();
  const ctx = {
    dataDir,
    clients: { handle: (method, fn) => handlers.set(method, fn), publish: () => {} },
    commands: { register: () => {} },
    services: { get: () => ({ notify: async () => ({ shown: true }) }) },
    setInterval: () => async () => {},
    http,
  };
  return { ctx, call: (method, params) => handlers.get(method)(params) };
}

function makeDates(count) {
  return Array.from({ length: count }, (_, i) => {
    const dt = new Date(Date.UTC(2026, 10, 19 + i));
    return dt.toISOString().slice(0, 10);
  });
}

function openMeteoDaysBody(daysCount, baseTemp = 20) {
  const dates = makeDates(daysCount);
  const hours = Array.from({ length: 24 }, (_, i) => {
    const h = 10 + i;
    const day = h < 24 ? dates[0] : dates[1] ?? dates[0];
    return `${day}T${String(h % 24).padStart(2, "0")}:00`;
  });
  return {
    current: {
      time: `${dates[0]}T10:00`,
      temperature_2m: baseTemp,
      apparent_temperature: baseTemp - 1,
      relative_humidity_2m: 60,
      weather_code: 2,
      is_day: 1,
      wind_speed_10m: 10,
      precipitation: 0,
    },
    hourly: {
      time: hours,
      temperature_2m: hours.map(() => baseTemp),
      precipitation_probability: hours.map(() => 10),
      weather_code: hours.map(() => 2),
      is_day: hours.map(() => 1),
      wind_speed_10m: hours.map(() => 10),
      uv_index: hours.map(() => 4),
    },
    daily: {
      time: dates,
      weather_code: dates.map((_, i) => (i % 2 === 0 ? 1 : 61)),
      temperature_2m_max: dates.map((_, i) => baseTemp + 2 + (i % 3)),
      temperature_2m_min: dates.map((_, i) => baseTemp - 6 + (i % 2)),
      precipitation_probability_max: dates.map(() => 20),
      sunrise: dates.map((d) => `${d}T06:30`),
      sunset: dates.map((d) => `${d}T17:10`),
      uv_index_max: dates.map(() => 5),
    },
    minutely_15: {
      time: [`${dates[0]}T10:00`, `${dates[0]}T10:15`],
      precipitation: [0, 0],
    },
  };
}

test("IP geolocation reads ipwho.is, falls back to get.geojs.io, and rejects cleanly when both fail", async () => {
  const primary = await locateCurrentCity(async (url) => {
    assert.equal(String(url), "https://ipwho.is/");
    return jsonResponse({
      success: true,
      city: "Hangzhou",
      region: "Zhejiang",
      country: "China",
      country_code: "cn",
      latitude: 30.2741,
      longitude: 120.1551,
      timezone: { id: "Asia/Shanghai" },
    });
  });
  assert.deepEqual(primary, {
    id: coordsId(30.2741, 120.1551),
    name: "Hangzhou",
    region: "Zhejiang",
    country: "China",
    countryCode: "CN",
    latitude: 30.2741,
    longitude: 120.1551,
    timezone: "Asia/Shanghai",
  });

  const seen = [];
  const fallback = await locateCurrentCity(async (url) => {
    const href = String(url);
    seen.push(href);
    if (href.includes("ipwho.is")) return jsonResponse({ success: false, message: "rate limited" });
    return jsonResponse({
      city: "Seattle",
      region: "Washington",
      country: "United States",
      country_code: "us",
      latitude: "47.6062",
      longitude: "-122.3321",
      timezone: "America/Los_Angeles",
    });
  });
  assert.deepEqual(seen, ["https://ipwho.is/", "https://get.geojs.io/v1/ip/geo.json"]);
  assert.equal(fallback.name, "Seattle");
  assert.equal(fallback.latitude, 47.6062);
  assert.equal(fallback.longitude, -122.3321);
  assert.equal(fallback.countryCode, "US");

  await assert.rejects(
    () =>
      locateCurrentCity(async () => {
        throw new Error("offline");
      }),
    /offline/,
  );
});

test("tempDotPosition aligns current temperature on the full forecast scale and clamps to today's bar", () => {
  assert.equal(tempDotPosition(18, 11, 21, 7, 21), 78.6);
  assert.equal(tempDotPosition(10, 5, 15, 0, 20), 50);
  assert.equal(tempDotPosition(25, 11, 21, 7, 21), 100);
  assert.equal(tempDotPosition(5, 11, 21, 7, 21), 28.6);
  assert.equal(tempDotPosition(15, 15, 15, 15, 15), 50);
  assert.equal(tempDotPosition(Number.NaN, 10, 20, 5, 25), null);
  assert.equal(shortDate("2026-11-26"), "11/26");
  assert.equal(shortDate("2026-03-05"), "3/5");
});

test("15-day forecast requests forecast_days=15 in one Open-Meteo call and fills NMC days 8..15", async () => {
  const seen = [];
  const forecast15 = await fetchOpenMeteo(
    { name: "London", region: "England", country: "UK", latitude: 51.5074, longitude: -0.1278 },
    "celsius",
    "best_match",
    async (url) => {
      seen.push(String(url));
      return jsonResponse(openMeteoDaysBody(15, 12));
    },
    15,
  );
  assert.equal(seen.length, 1);
  assert.match(seen[0], /forecast_days=15/);
  assert.equal(forecast15.daily.length, 15);

  const dates = makeDates(15);
  const nmcDates = dates.slice(0, 7);
  const nmcAuto = await fetchWeatherWithFallback(
    { name: "杭州", region: "浙江", country: "中国", countryCode: "CN", latitude: 30.2741, longitude: 120.1551, nmcStationId: "58457" },
    "celsius",
    "auto",
    true,
    async (url) => {
      const href = String(url);
      if (href.includes("www.nmc.cn")) {
        return jsonResponse({
          data: {
            real: {
              publish_time: `${dates[0]} 10:00`,
              weather: { temperature: 18, feelst: 17, humidity: 65, rain: 0, info: "多云" },
              wind: { speed: 2 },
            },
            predict: {
              detail: nmcDates.map((date) => ({
                date,
                day: { weather: { info: "多云", temperature: "21" } },
                night: { weather: { info: "阴", temperature: "11" } },
                precipitation: 0,
              })),
            },
          },
        });
      }
      return jsonResponse(openMeteoDaysBody(15, 18));
    },
    15,
  );
  assert.equal(nmcAuto.sourceUsed, "nmc");
  assert.equal(nmcAuto.forecast.daily.length, 15);
  assert.equal(nmcAuto.forecast.daily[0].max, 21);
  assert.equal(nmcAuto.forecast.daily[14].date, dates[14]);
});

test("weather host: locateCity is opt-in, 7/15 day switching reuses cache, and offline unit switch preserves fetchedAt", async () => {
  const requests = [];
  let offline = false;

  const http = {
    fetch: async (url) => {
      const href = String(url);
      requests.push(href);
      if (offline) throw new Error("network down");
      if (href.includes("ipwho.is")) {
        return jsonResponse({
          success: true,
          city: "Tokyo",
          region: "Tokyo",
          country: "Japan",
          country_code: "JP",
          latitude: 35.6762,
          longitude: 139.6503,
          timezone: { id: "Asia/Tokyo" },
        });
      }
      if (href.includes("www.nmc.cn")) throw new Error("skip nmc");
      const daysMatch = /forecast_days=(\d+)/.exec(href);
      const count = daysMatch ? Number(daysMatch[1]) : 7;
      return jsonResponse(openMeteoDaysBody(count, 20));
    },
  };

  const { ctx, call } = fakeContext("v17-host", http);
  apply(ctx);
  await call("setConfig", { city: "" });
  assert.equal(
    requests.some((u) => u.includes("ipwho.is") || u.includes("get.geojs.io")),
    false,
    "IP geolocation must not run automatically before the user clicks Locate",
  );

  const located = await call("locateCity");
  assert.equal(located.place.name, "Tokyo");
  const added = await call("addCity", { place: located.place });
  assert.equal(added.config.forecastDays, 7);
  assert.equal(added.forecast.daily.length, 7);

  const before15 = requests.length;
  const fifteen = await call("setConfig", { forecastDays: 15 });
  assert.equal(fifteen.config.forecastDays, 15);
  assert.equal(fifteen.forecast.daily.length, 15);
  assert.ok(requests.slice(before15).some((u) => u.includes("forecast_days=15")));
  const fetchedAt15 = fifteen.fetchedAt;
  assert.equal(typeof fetchedAt15, "number");

  offline = true;
  const beforeOffline = requests.length;
  const backTo7 = await call("setConfig", { forecastDays: 7 });
  assert.equal(backTo7.forecast.daily.length, 7);
  assert.equal(backTo7.fetchedAt, fetchedAt15);
  assert.equal(requests.length, beforeOffline, "switching 15 -> 7 must reuse cache without network");

  const backTo15 = await call("setConfig", { forecastDays: 15 });
  assert.equal(backTo15.forecast.daily.length, 15);
  assert.equal(backTo15.fetchedAt, fetchedAt15);
  assert.equal(requests.length, beforeOffline, "switching 7 -> 15 with 15 days cached must reuse cache without network");

  const converted = await call("setConfig", { units: "fahrenheit" });
  assert.equal(converted.config.units, "fahrenheit");
  assert.equal(converted.forecast.current.temp, 68);
  assert.equal(converted.forecast.daily.length, 15);
  assert.equal(converted.fetchedAt, fetchedAt15);
  assert.equal(converted.problem, null);
  assert.equal(requests.length, beforeOffline, "offline unit switch must not hit network or change fetchedAt");
});
