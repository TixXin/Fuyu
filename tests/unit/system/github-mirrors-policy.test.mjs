import assert from "node:assert/strict";
import { mkdtempSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import {
  DIRECT,
  MIRROR_PREFIXES,
  createMarketDownloader,
  normalizeMirrorPolicy,
  orderedSourceNames,
  sourcesFor,
} from "../../../src/desktop/ui/features/updater/host/marketSources.mjs";
import { textRes } from "../market/market-v3-fixtures.mjs";

const ASSET = "https://github.com/TixXin/fuyu/releases/download/v1.0.0/demo.fuyu";

test("disabled acceleration forces direct GitHub only even with fixed site and probe history", () => {
  const policy = {
    enabled: false,
    mode: "fixed",
    fixedId: "gh-proxy.com",
    probed: [{ id: "gh-proxy.org", ok: true, latencyMs: 60 }],
  };
  assert.deepEqual(orderedSourceNames(policy), [DIRECT]);
  assert.deepEqual(sourcesFor(ASSET, policy), [{ name: DIRECT, prefix: "" }]);
});

test("auto mode orders reachable sources by latency, unprobed next, and failed last", () => {
  const policy = {
    enabled: true,
    mode: "auto",
    fixedId: null,
    probed: [
      { id: DIRECT, ok: true, latencyMs: 380 },
      { id: "gh-proxy.org", ok: false, latencyMs: null },
      { id: "gh-proxy.com", ok: true, latencyMs: 95 },
      { id: "hk.gh-proxy.org", ok: true, latencyMs: 160 },
    ],
  };
  assert.deepEqual(orderedSourceNames(policy), [
    "gh-proxy.com",
    "hk.gh-proxy.org",
    DIRECT,
    "ghproxy.net",
    "gh-proxy.org",
  ]);
});

test("fixed mode puts the pinned site first and falls back sequentially in probed order", async () => {
  const asked = [];
  const policy = {
    enabled: true,
    mode: "fixed",
    fixedId: "ghproxy.net",
    probed: [
      { id: "gh-proxy.com", ok: true, latencyMs: 90 },
      { id: DIRECT, ok: false, latencyMs: null },
    ],
  };
  const downloader = createMarketDownloader({
    policy,
    fetchImpl: async (target) => {
      asked.push(target);
      if (target.startsWith("https://gh-proxy.com/")) return textRes("from-fallback");
      return textRes("", 503);
    },
  });
  const body = await downloader.run(ASSET, async (source) => (await source.get(ASSET, {})).text);
  assert.equal(body, "from-fallback");
  assert.deepEqual(asked, [`https://ghproxy.net/${ASSET}`, `https://gh-proxy.com/${ASSET}`]);
});

test("unknown fixedId is rejected and falls back to the first built-in mirror", () => {
  const normalized = normalizeMirrorPolicy({
    enabled: true,
    mode: "fixed",
    fixedId: "evil.example.com",
    probed: [{ id: "evil.example.com", ok: true, latencyMs: 1 }],
  });
  assert.equal(normalized.fixedId, "gh-proxy.org");
  assert.deepEqual(normalized.probed, []);
});

test("a saved choice of the retired mirror moves to a working one, and its speed test result is dropped", () => {
  const probed = [
    { id: "ghfast.top", ok: true, latencyMs: 5 },
    { id: "gh-proxy.com", ok: true, latencyMs: 90 },
  ];
  const fixed = { enabled: true, mode: "fixed", fixedId: "ghfast.top", probed };
  assert.deepEqual(normalizeMirrorPolicy(fixed), { ...fixed, fixedId: "gh-proxy.org", probed: [probed[1]] });
  assert.deepEqual(orderedSourceNames(fixed), ["gh-proxy.org", "gh-proxy.com", DIRECT, "hk.gh-proxy.org", "ghproxy.net"]);
  assert.deepEqual(orderedSourceNames({ ...fixed, mode: "auto" }), ["gh-proxy.com", DIRECT, "gh-proxy.org", "hk.gh-proxy.org", "ghproxy.net"]);
});

test("downloader hot-reloads github-mirrors.json changes and honors direct-only and fixed strategies", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-mirrors-policy-"));
  const file = join(dir, "github-mirrors.json");
  try {
    const asked = [];
    const downloader = createMarketDownloader({
      mirrorsFile: file,
      fetchImpl: async (target) => {
        asked.push(target);
        return textRes("ok");
      },
    });
    const fetchOnce = () => downloader.run(ASSET, async (source) => (await source.get(ASSET, {})).text);

    writeFileSync(file, JSON.stringify({ enabled: true, mode: "fixed", fixedId: "hk.gh-proxy.org", probed: [] }));
    utimesSync(file, new Date(1_700_000_001_000), new Date(1_700_000_001_000));
    await fetchOnce();
    assert.deepEqual(asked, [`https://hk.gh-proxy.org/${ASSET}`]);

    asked.length = 0;
    writeFileSync(file, JSON.stringify({ enabled: false, mode: "fixed", fixedId: "hk.gh-proxy.org", probed: [] }));
    utimesSync(file, new Date(1_700_000_002_000), new Date(1_700_000_002_000));
    await fetchOnce();
    assert.deepEqual(asked, [ASSET]);

    asked.length = 0;
    writeFileSync(
      file,
      JSON.stringify({
        enabled: true,
        mode: "auto",
        fixedId: null,
        probed: [{ id: "gh-proxy.com", ok: true, latencyMs: 75 }],
      }),
    );
    utimesSync(file, new Date(1_700_000_003_000), new Date(1_700_000_003_000));
    await fetchOnce();
    assert.deepEqual(asked, [`https://gh-proxy.com/${ASSET}`]);
    assert.equal(MIRROR_PREFIXES.length, 4);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
