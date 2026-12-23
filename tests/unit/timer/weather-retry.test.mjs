import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { apply } from "../../../plugins/v3/official/weather/src/host.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-weather-retry-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const CITY = { id: "paris", query: "Paris", name: "Paris", region: "", country: "France", countryCode: "FR", latitude: 48.85, longitude: 2.35 };
const MINUTE = 60_000;
const settle = async () => { for (let round = 0; round < 50; round += 1) await new Promise((resolve) => setImmediate(resolve)); };

function openMeteoBody() {
  const dates = Array.from({ length: 7 }, (_, index) => new Date(Date.now() + index * 86_400_000).toISOString().slice(0, 10));
  const hours = dates.slice(0, 2).flatMap((date) => Array.from({ length: 24 }, (_, hour) => `${date}T${String(hour).padStart(2, "0")}:00`));
  const fill = (list, value) => list.map(() => value);
  return {
    timezone: "GMT",
    utc_offset_seconds: 0,
    current: { time: new Date().toISOString().slice(0, 16), temperature_2m: 9, apparent_temperature: 8, relative_humidity_2m: 60, wind_speed_10m: 5, weather_code: 0, is_day: 1, precipitation: 0 },
    hourly: { time: hours, temperature_2m: fill(hours, 9), precipitation_probability: fill(hours, 0), precipitation: fill(hours, 0), weather_code: fill(hours, 0), is_day: fill(hours, 1), wind_speed_10m: fill(hours, 5) },
    daily: { time: dates, weather_code: fill(dates, 0), temperature_2m_max: fill(dates, 12), temperature_2m_min: fill(dates, 3), precipitation_probability_max: fill(dates, 0), sunrise: dates.map((date) => `${date}T08:00`), sunset: dates.map((date) => `${date}T17:00`) },
  };
}

function start(label, network) {
  const dataDir = join(scratch, label);
  mkdirSync(dataDir, { recursive: true });
  writeFileSync(join(dataDir, "config.json"), JSON.stringify({ version: 3, cities: [CITY], activeCityId: CITY.id, weatherSource: "open-meteo", autoFallback: false, rainAlert: false, extremeAlert: false, refreshMinutes: 180 }));
  const handlers = new Map();
  const timers = new Set();
  const requests = [];
  apply({
    dataDir,
    clients: { handle: (method, fn) => handlers.set(method, fn), publish() {} },
    commands: { register() {} },
    services: { get: () => ({ notify: async () => ({ shown: true }) }) },
    setInterval(run, ms) {
      const timer = { run, ms };
      timers.add(timer);
      return async () => { timers.delete(timer); };
    },
    http: {
      fetch: async (url) => {
        requests.push(String(url));
        if (!network.up) throw Object.assign(new Error("no route"), { code: "ENETUNREACH" });
        const text = JSON.stringify(openMeteoBody());
        return { ok: true, status: 200, statusText: "OK", url: "", headers: {}, text: async () => text, json: async () => JSON.parse(text), arrayBuffer: async () => new ArrayBuffer(0) };
      },
    },
  });
  const waiting = () => [...timers].filter((timer) => timer.ms < 180 * MINUTE);
  return {
    requests,
    delays: () => waiting().map((timer) => timer.ms / MINUTE),
    fire: async () => { for (const timer of waiting()) timer.run(); await settle(); },
    call: (method) => handlers.get(method)(),
  };
}

test("weather tries again soon after a failure, waits longer each time, and stops once it has the weather", async () => {
  const network = { up: false };
  const weather = start("retry", network);
  await settle();
  assert.equal((await weather.call("getState")).problem.kind, "unreachable");
  const waits = [];
  for (let round = 0; round < 5; round += 1) {
    waits.push(...weather.delays());
    await weather.fire();
  }
  assert.deepEqual(waits, [1, 2, 5, 10, 10]);

  network.up = true;
  await weather.fire();
  const state = await weather.call("getState");
  assert.equal(state.problem, null);
  assert.equal(state.forecast.current.temp, 9);
  assert.deepEqual(weather.delays(), []);
});

test("refreshing again while a refresh is running shares it instead of asking the network twice", async () => {
  const weather = start("shared", { up: true });
  await settle();
  const before = weather.requests.length;
  const first = weather.call("refresh");
  const second = weather.call("refresh");
  await Promise.all([first, second]);
  const single = weather.requests.length - before;
  await weather.call("refresh");
  assert.equal(weather.requests.length - before, single * 2);
});
