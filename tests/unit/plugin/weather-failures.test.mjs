import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { ControlledNetGateway } from "../../../packages/plugin-base/src/host/net-gateway.mjs";
import { problemKind } from "../../../plugins/v3/official/weather/src/failures.ts";
import { apply } from "../../../plugins/v3/official/weather/src/host.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-weather-failures-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const HOSTS = ["www.nmc.cn", "api.open-meteo.com", "api.met.no", "wttr.in", "photon.komoot.io", "geocoding-api.open-meteo.com"];
const HANGZHOU = { id: "hz", query: "杭州", name: "杭州", region: "浙江", country: "中国", countryCode: "CN", latitude: 30.29, longitude: 120.16 };
const PUBLIC = [{ address: "93.184.216.34", family: 4 }];
const PRIVATE = [{ address: "192.168.1.1", family: 4 }];
const noDns = async () => { throw Object.assign(new Error("getaddrinfo ENOTFOUND"), { code: "ENOTFOUND" }); };

async function startWith(label, { config = {}, lookup, send = async () => new Response("{}") }) {
  const gateway = new ControlledNetGateway({ rulesOf: () => HOSTS, useRealTransport: false, lookupImpl: lookup, fetchImpl: async (url) => send(new URL(String(url)).hostname) });
  const dataDir = join(scratch, label);
  mkdirSync(dataDir, { recursive: true });
  writeFileSync(join(dataDir, "config.json"), JSON.stringify({ version: 3, cities: [HANGZHOU], activeCityId: "hz", weatherSource: "auto", autoFallback: true, ...config }));
  const handlers = new Map();
  apply({
    dataDir,
    clients: { handle: (method, fn) => handlers.set(method, fn), publish() {} },
    commands: { register() {} },
    services: { get: () => ({ notify: async () => ({ shown: true }) }) },
    setInterval: () => async () => {},
    http: { fetch: (input, init) => gateway.execute({ plugin: "@fuyu/weather", input, init }) },
  });
  return (method, params) => handlers.get(method)(params);
}

const refreshWith = async (label, options) => (await (await startWith(label, options))("refresh")).problem;

const kinds = (problem) => problem.failures.map((item) => `${item.source}:${item.kind}`);

test("no DNS at all reads as offline, and every source tried is kept", async () => {
  const problem = await refreshWith("offline", { lookup: noDns });
  assert.equal(problem.kind, "offline");
  assert.deepEqual(kinds(problem), ["nmc:noConnection", "open-meteo-cma:noConnection", "metno:noConnection", "open-meteo:noConnection", "wttr:noConnection"]);
});

test("addresses Fuyu refuses read as blocked, not as offline", async () => {
  const problem = await refreshWith("blocked", { lookup: async () => PRIVATE });
  assert.equal(problem.kind, "blocked");
  assert.ok(problem.failures.every((item) => item.kind === "blocked" && item.code === "undeclared-network"));
});

test("a mix keeps each source's own kind, and an answer from any source rules out offline", async () => {
  const problem = await refreshWith("mixed", {
    lookup: async (host) => (host === "wttr.in" ? PRIVATE : host === "api.met.no" ? PUBLIC : noDns()),
    send: async () => new Response("busy", { status: 503 }),
  });
  assert.deepEqual(kinds(problem), ["nmc:noConnection", "open-meteo-cma:noConnection", "metno:source", "open-meteo:noConnection", "wttr:blocked"]);
  assert.equal(problem.failures[2].code, "HTTP 503");
  assert.equal(problem.kind, "failed");
});

test("one chosen source that cannot be reached is not called offline", async () => {
  const problem = await refreshWith("single", { config: { weatherSource: "open-meteo", autoFallback: false }, lookup: noDns });
  assert.deepEqual([problem.kind, kinds(problem)], ["unreachable", ["open-meteo:noConnection"]]);
});

test("a city that was never located reports the search failures the same way", async () => {
  const city = { ...HANGZHOU, latitude: null, longitude: null };
  const problem = await refreshWith("search", { config: { cities: [city] }, lookup: noDns });
  assert.deepEqual([problem.kind, kinds(problem)], ["offline", ["Open-Meteo:noConnection", "Photon:noConnection"]]);
});

test("a timeout and a plain fetch failure on an older Fuyu count as no connection", async () => {
  const timeout = new DOMException("The operation was aborted due to timeout", "TimeoutError");
  const refused = Object.assign(new TypeError("fetch failed"), { cause: Object.assign(new Error("connect"), { code: "ECONNREFUSED" }) });
  for (const [index, error] of [timeout, refused].entries()) {
    const problem = await refreshWith(`older-${index}`, { lookup: async () => PUBLIC, send: async () => { throw error; } });
    assert.equal(problem.kind, "offline");
  }
});

test("blocked wins only when it is the most common reason", () => {
  const list = (...items) => items.map((kind) => ({ source: "nmc", kind, code: null }));
  assert.equal(problemKind(list("blocked", "noConnection", "noConnection")), "offline");
  assert.equal(problemKind(list("blocked", "blocked", "noConnection")), "blocked");
  assert.equal(problemKind(list("noConnection", "noConnection", "blocked", "source")), "blocked");
  assert.equal(problemKind([]), "failed");
});

test("a city search that fails returns the reason, and one that finds nothing returns no problem", async () => {
  const offline = await (await startWith("find-offline", { lookup: noDns }))("searchCities", { query: "杭州" });
  assert.deepEqual([offline.results, offline.problem.kind, kinds(offline.problem)], [[], "offline", ["Open-Meteo:noConnection", "Photon:noConnection"]]);
  const blocked = await (await startWith("find-blocked", { lookup: async () => PRIVATE }))("searchCities", { query: "杭州" });
  assert.equal(blocked.problem.kind, "blocked");
  const nothing = await (await startWith("find-nothing", { lookup: async () => PUBLIC }))("searchCities", { query: "杭州" });
  assert.deepEqual(nothing, { results: [], problem: null });
});
