import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, describe, test } from "node:test";
import { apply } from "../../../plugins/v3/official/weather/src/host.ts";

const WINDOW_WAITS_MS = 10_000;
const LIMIT_MS = 8_000;
const scratch = mkdtempSync(join(tmpdir(), "fuyu-weather-slow-"));
let awake;
before(() => { awake = setInterval(() => {}, 1000); });
after(() => {
  clearInterval(awake);
  rmSync(scratch, { recursive: true, force: true });
});

const OPEN_METEO = "geocoding-api.open-meteo.com";
const PHOTON = "photon.komoot.io";
const suzhou = { name: "苏州", admin1: "江苏", country: "中国", country_code: "CN", latitude: 31.3, longitude: 120.62 };
const suzhouPhoton = { geometry: { coordinates: [120.62, 31.3] }, properties: { name: "苏州市", state: "江苏省", country: "中国", countrycode: "CN", osm_key: "place" } };
const located = { city: "Suzhou", region: "Jiangsu", country: "China", country_code: "CN", latitude: "31.3", longitude: "120.62", timezone: "Asia/Shanghai" };

const hang = (signal) => new Promise((_resolve, reject) => signal?.addEventListener("abort", () => reject(signal.reason)));
const deaf = () => new Promise(() => {});
const answer = (body, ms = 0) => async () => {
  await new Promise((resolve) => setTimeout(resolve, ms));
  return Response.json(body);
};
const broken = async () => new Response("busy", { status: 503 });

let count = 0;
function pluginWith(answers) {
  const dataDir = join(scratch, String(++count));
  mkdirSync(dataDir, { recursive: true });
  const handlers = new Map();
  apply({
    dataDir,
    clients: { handle: (method, fn) => handlers.set(method, fn), publish() {} },
    commands: { register() {} },
    services: { get: () => ({ notify: async () => ({ shown: true }) }) },
    setInterval: () => async () => {},
    http: { fetch: (input, init) => (answers[new URL(String(input)).hostname] ?? hang)(init?.signal) },
  });
  return async (method, params) => {
    const started = Date.now();
    let timer;
    const late = new Promise((_resolve, reject) => {
      timer = setTimeout(() => reject(new Error(`${method} got no answer in ${WINDOW_WAITS_MS} ms`)), WINDOW_WAITS_MS);
    });
    const value = await Promise.race([handlers.get(method)(params), late]).finally(() => clearTimeout(timer));
    return { value, ms: Date.now() - started };
  };
}

const search = (answers) => pluginWith(answers)("searchCities", { query: "苏州" });
const kinds = (problem) => problem.failures.map((item) => `${item.source}:${item.kind}`);

describe("weather lookups with slow sources", { concurrency: true }, () => {
  test("one search source hangs: the other one's cities come back shortly after they arrive", async () => {
    for (const answers of [
      { [OPEN_METEO]: answer({ results: [suzhou] }, 300), [PHOTON]: hang },
      { [OPEN_METEO]: hang, [PHOTON]: answer({ features: [suzhouPhoton] }, 300) },
    ]) {
      const { value, ms } = await search(answers);
      assert.equal(value.problem, null);
      assert.ok(value.results[0].name.startsWith("苏州"));
      assert.ok(ms < 4_000, `${ms} ms`);
    }
  });

  test("a second source that answers within the grace time is still merged in", async () => {
    const { value } = await search({
      [OPEN_METEO]: answer({ results: [suzhou] }),
      [PHOTON]: answer({ features: [{ ...suzhouPhoton, geometry: { coordinates: [116.98, 33.63] }, properties: { ...suzhouPhoton.properties, name: "宿州市", state: "安徽省" } }] }, 500),
    });
    assert.deepEqual(value.results.map((place) => place.name), ["苏州", "宿州市"]);
  });

  test("an empty answer does not end the search before the slower source answers", async () => {
    const { value } = await search({ [OPEN_METEO]: answer({}), [PHOTON]: answer({ features: [suzhouPhoton] }, 2_500) });
    assert.equal(value.results[0].name, "苏州市");
  });

  test("both search sources hang: it says they could not be reached, before the window gives up", async () => {
    for (const { value, ms } of await Promise.all([search({}), search({ [OPEN_METEO]: deaf, [PHOTON]: deaf })])) {
      assert.deepEqual([value.results, value.problem.kind, kinds(value.problem)], [[], "offline", ["Open-Meteo:noConnection", "Photon:noConnection"]]);
      assert.ok(ms < LIMIT_MS, `${ms} ms`);
    }
  });

  test("one search source fails and the other finds nothing: the failure is reported, not an empty list", async () => {
    const failed = await search({ [OPEN_METEO]: broken, [PHOTON]: answer({ features: [] }) });
    assert.deepEqual([failed.value.results, failed.value.problem?.kind, failed.value.problem?.failures], [[], "failed", [{ source: "Open-Meteo", kind: "source", code: "HTTP 503" }]]);
    const hung = await search({ [OPEN_METEO]: answer({}), [PHOTON]: hang });
    assert.deepEqual([hung.value.problem?.kind, kinds(hung.value.problem)], ["unreachable", ["Photon:noConnection"]]);
    assert.ok(hung.ms < LIMIT_MS, `${hung.ms} ms`);
  });

  test("locating moves on to the second service when the first one hangs", async () => {
    const { value, ms } = await pluginWith({ "ipwho.is": deaf, "get.geojs.io": answer(located) })("locateCity");
    assert.equal(value.place?.name, "Suzhou");
    assert.ok(ms < LIMIT_MS, `${ms} ms`);
  });

  test("locating says why it failed, before the window gives up", async () => {
    const { value, ms } = await pluginWith({})("locateCity");
    assert.deepEqual([value.place, value.problem?.kind, kinds(value.problem)], [null, "offline", ["ipwho.is:noConnection", "get.geojs.io:noConnection"]]);
    assert.ok(ms < LIMIT_MS, `${ms} ms`);
    const refused = await pluginWith({ "ipwho.is": broken, "get.geojs.io": answer({}) })("locateCity");
    assert.deepEqual([refused.value.problem.kind, kinds(refused.value.problem)], ["failed", ["ipwho.is:source", "get.geojs.io:source"]]);
  });
});
