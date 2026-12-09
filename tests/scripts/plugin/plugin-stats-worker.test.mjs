import assert from "node:assert/strict";
import { test } from "node:test";
import { encodeDownloadRedirectUrl, mergeInstallStats } from "../../../scripts/plugins-v3/apply-install-stats.mjs";
import {
  createMemoryKv,
  createStatsHandler,
  isAllowedRedirectUrl,
  parseDownloadRoute,
} from "../../../scripts/plugins-v3/stats-worker/core.mjs";

function sampleIndex(overrideUrl = null) {
  return {
    format: 3,
    serial: 1796737165,
    plugins: [
      {
        name: "@fuyu/weather",
        versions: [
          {
            version: "1.8.0",
            url: overrideUrl ?? "https://github.com/TixXin/fuyu-plugins/releases/download/v3.fuyu.weather@1.8.0/fuyu-weather-1.8.0.fuyu",
          },
        ],
      },
      {
        name: "@fuyu/alarm",
        stats: { installs: 42 },
        versions: [
          {
            version: "1.2.1",
            url: "https://github.com/TixXin/fuyu-plugins/releases/download/v3.fuyu.alarm@1.2.1/fuyu-alarm-1.2.1.fuyu",
          },
        ],
      },
    ],
  };
}

function makeFixture({ index = sampleIndex(), initialNow = Date.parse("2026-12-09T01:00:00Z"), envOverrides = {} } = {}) {
  let currentNow = initialNow;
  const kv = createMemoryKv(() => currentNow);
  const handler = createStatsHandler({
    now: () => currentNow,
    fetch: async () => new Response(JSON.stringify(index), { status: 200, headers: { "content-type": "application/json" } }),
  });
  const env = {
    STATS_KV: kv,
    HASH_SALT: "test-salt-value",
    ...envOverrides,
  };
  return {
    handler,
    env,
    advanceMs(ms) {
      currentNow += ms;
    },
  };
}

test("parseDownloadRoute and isAllowedRedirectUrl validate scoped plugin paths and redirect hosts", () => {
  assert.deepEqual(parseDownloadRoute("/download/@fuyu/weather/1.8.0"), {
    pluginName: "@fuyu/weather",
    version: "1.8.0",
  });
  assert.deepEqual(parseDownloadRoute("/download/%40fuyu%2Fweather/1.8.0"), {
    pluginName: "@fuyu/weather",
    version: "1.8.0",
  });
  assert.equal(parseDownloadRoute("/download/bad..name/1.0.0"), null);
  assert.equal(isAllowedRedirectUrl("https://github.com/TixXin/fuyu-plugins/releases/download/a/b.fuyu"), true);
  assert.equal(isAllowedRedirectUrl("http://github.com/TixXin/fuyu-plugins/releases/download/a/b.fuyu"), false);
  assert.equal(isAllowedRedirectUrl("https://evil.example/a.fuyu"), false);
});

test("download redirects count once per IP per day, ignore HEAD/continuation ranges, and count across days or IPs", async () => {
  const fixture = makeFixture();
  const url = "https://stats.fuyu.app/download/@fuyu/weather/1.8.0";

  const first = await fixture.handler(new Request(url, { headers: { "cf-connecting-ip": "203.0.113.1" } }), fixture.env);
  assert.equal(first.status, 302);
  assert.equal(first.headers.get("x-fuyu-stats-counted"), "1");
  assert.match(first.headers.get("location") ?? "", /fuyu-weather-1\.8\.0\.fuyu$/);

  const duplicate = await fixture.handler(new Request(url, { headers: { "cf-connecting-ip": "203.0.113.1" } }), fixture.env);
  assert.equal(duplicate.status, 302);
  assert.equal(duplicate.headers.get("x-fuyu-stats-counted"), "0");

  const head = await fixture.handler(new Request(url, { method: "HEAD", headers: { "cf-connecting-ip": "203.0.113.2" } }), fixture.env);
  assert.equal(head.status, 302);
  assert.equal(head.headers.get("x-fuyu-stats-counted"), "0");

  const rangeCont = await fixture.handler(
    new Request(url, { headers: { "cf-connecting-ip": "203.0.113.2", range: "bytes=4096-" } }),
    fixture.env,
  );
  assert.equal(rangeCont.status, 302);
  assert.equal(rangeCont.headers.get("x-fuyu-stats-counted"), "0");

  const secondIp = await fixture.handler(new Request(url, { headers: { "cf-connecting-ip": "203.0.113.2" } }), fixture.env);
  assert.equal(secondIp.headers.get("x-fuyu-stats-counted"), "1");

  fixture.advanceMs(24 * 3600 * 1000);
  const nextDay = await fixture.handler(new Request(url, { headers: { "cf-connecting-ip": "203.0.113.1" } }), fixture.env);
  assert.equal(nextDay.headers.get("x-fuyu-stats-counted"), "1");

  const statsResp = await fixture.handler(new Request("https://stats.fuyu.app/stats.json"), fixture.env);
  assert.equal(statsResp.status, 200);
  const stats = await statsResp.json();
  assert.deepEqual(stats.installs, { "@fuyu/weather": 3 });
});

test("rate limit and hourly spike cap keep serving 302 redirects while capping counts", async () => {
  const fixture = makeFixture({
    envOverrides: { RATE_LIMIT_PER_MINUTE: "1", HOURLY_SPIKE_CAP: "2" },
  });
  const wUrl = "https://stats.fuyu.app/download/@fuyu/weather/1.8.0";
  const aUrl = "https://stats.fuyu.app/download/@fuyu/alarm/1.2.1";

  const r1 = await fixture.handler(new Request(wUrl, { headers: { "cf-connecting-ip": "198.51.100.1" } }), fixture.env);
  assert.equal(r1.status, 302);
  assert.equal(r1.headers.get("x-fuyu-stats-counted"), "1");

  const r2 = await fixture.handler(new Request(aUrl, { headers: { "cf-connecting-ip": "198.51.100.1" } }), fixture.env);
  assert.equal(r2.status, 302);
  assert.equal(r2.headers.get("x-fuyu-stats-counted"), "0");

  const r3 = await fixture.handler(new Request(wUrl, { headers: { "cf-connecting-ip": "198.51.100.2" } }), fixture.env);
  assert.equal(r3.headers.get("x-fuyu-stats-counted"), "1");

  const r4 = await fixture.handler(new Request(wUrl, { headers: { "cf-connecting-ip": "198.51.100.3" } }), fixture.env);
  assert.equal(r4.status, 302);
  assert.equal(r4.headers.get("x-fuyu-stats-counted"), "0");

  const stats = await (await fixture.handler(new Request("https://stats.fuyu.app/stats.json"), fixture.env)).json();
  assert.deepEqual(stats.installs, { "@fuyu/weather": 2 });
});

test("blocks untrusted redirect hosts and enforces optional bearer auth on /stats.json", async () => {
  const bad = makeFixture({ index: sampleIndex("https://untrusted.example/malicious.fuyu") });
  const badResp = await bad.handler(new Request("https://stats.fuyu.app/download/@fuyu/weather/1.8.0"), bad.env);
  assert.equal(badResp.status, 502);

  const authed = makeFixture({ envOverrides: { STATS_READ_TOKEN: "reader-secret" } });
  const denied = await authed.handler(new Request("https://stats.fuyu.app/stats.json"), authed.env);
  assert.equal(denied.status, 401);
  const allowed = await authed.handler(
    new Request("https://stats.fuyu.app/stats.json", { headers: { authorization: "Bearer reader-secret" } }),
    authed.env,
  );
  assert.equal(allowed.status, 200);
});

test("mergeInstallStats writes non-negative installs, prevents accidental decreases, and optionally rewrites URLs", () => {
  const index = sampleIndex();
  const merged = mergeInstallStats(index, {
    installs: {
      "@fuyu/weather": 125,
      "@fuyu/alarm": 10,
      "@unknown/plugin": 999,
    },
  });
  assert.equal(merged.changed, true);
  assert.equal(merged.index.plugins[0].stats.installs, 125);
  assert.equal(merged.index.plugins[1].stats.installs, 42);
  assert.equal(merged.skippedDecrease.length, 1);

  const forced = mergeInstallStats(
    index,
    { installs: { "@fuyu/alarm": 10 } },
    { allowDecrease: true, rewriteDownloadBase: "https://stats.fuyu.app/" },
  );
  assert.equal(forced.index.plugins[1].stats.installs, 10);
  assert.equal(
    forced.index.plugins[0].versions[0].url,
    encodeDownloadRedirectUrl("https://stats.fuyu.app", "@fuyu/weather", "1.8.0"),
  );
  assert.equal(
    forced.index.plugins[0].versions[0].url,
    "https://stats.fuyu.app/download/@fuyu/weather/1.8.0",
  );
});
