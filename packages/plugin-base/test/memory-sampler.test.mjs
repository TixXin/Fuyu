import assert from "node:assert/strict";
import test from "node:test";
import { MemorySampler, attributeSamplingProfile, computeHeapDeltas, matchUrlToModule, normalizeModuleUrl } from "../src/host/memory.mjs";
import { startHost } from "../src/host/kernel.mjs";
import { config, workspace } from "./workspace.mjs";

test("normalizeModuleUrl normalizes Windows drives, backslashes and query strings", () => {
  assert.equal(normalizeModuleUrl("file:///C:/Users/me/plugins/a/index.mjs?v=1#top"), "file:///c:/Users/me/plugins/a/index.mjs");
  assert.equal(normalizeModuleUrl("file:///Users/me/plugins/a/index.mjs?t=9"), "file:///Users/me/plugins/a/index.mjs");
  assert.equal(normalizeModuleUrl("node:internal/streams/readable"), "");
  assert.equal(normalizeModuleUrl(""), "");
});

test("attributeSamplingProfile attributes nested runtime frames to the nearest plugin module", () => {
  const roots = [
    { id: "@fuyu/weather-pro", prefix: "file:///plugins/weather-pro/", dir: true },
    { id: "@fuyu/weather", prefix: "file:///plugins/weather/", dir: true },
    { id: "todos", prefix: "file:///builtins/todos/", dir: true },
  ].sort((a, b) => b.prefix.length - a.prefix.length);

  assert.equal(matchUrlToModule("file:///plugins/weather-pro/index.mjs", roots), "@fuyu/weather-pro");
  assert.equal(matchUrlToModule("file:///plugins/weather/fetch.mjs", roots), "@fuyu/weather");
  assert.equal(matchUrlToModule("node:internal/undici", roots), null);

  const profile = {
    head: {
      callFrame: { url: "" },
      selfSize: 1000,
      children: [
        {
          callFrame: { url: "file:///plugins/weather/index.mjs" },
          selfSize: 500,
          children: [
            {
              callFrame: { url: "node:internal/deps/undici/undici.js" },
              selfSize: 2000,
              children: [],
            },
            {
              callFrame: { url: "file:///builtins/todos/host/index.mjs" },
              selfSize: 700,
              children: [],
            },
          ],
        },
        {
          callFrame: { url: "file:///plugins/weather-pro/cache.mjs" },
          selfSize: 4096,
          children: [],
        },
      ],
    },
  };

  const totals = attributeSamplingProfile(profile, roots);
  assert.equal(totals.get("@fuyu/weather"), 2500);
  assert.equal(totals.get("todos"), 700);
  assert.equal(totals.get("@fuyu/weather-pro"), 4096);
  assert.equal(totals.size, 3);
});

test("computeHeapDeltas waits for the minimum span and compares against the window baseline", () => {
  const t0 = 100_000;
  const history = [
    { at: t0, bytes: new Map([["a", 1_000_000], ["b", 500_000]]) },
    { at: t0 + 30_000, bytes: new Map([["a", 1_500_000], ["b", 500_000]]) },
  ];
  assert.equal(computeHeapDeltas([{ at: t0, bytes: new Map([["a", 100]]) }], new Map([["a", 200]]), t0 + 5_000).size, 0);

  const deltas = computeHeapDeltas(history, new Map([["a", 3_000_000], ["b", 400_000], ["c", 900_000]]), t0 + 60_000);
  assert.equal(deltas.get("a"), 2_000_000);
  assert.equal(deltas.get("b"), -100_000);
  assert.equal(deltas.has("c"), false);
});

test("MemorySampler captures live JS heap retained by a plugin loaded via startHost", async () => {
  const space = workspace({
    "heavy.mjs": `export const name = "heavy";
const bag = [];
export function apply() {
  for (let i = 0; i < 60000; i++) bag.push({ i, payload: "x".repeat(64) });
}
export function size() { return bag.length; }
`,
    "plugins.yml": config([{ id: "heavy", name: "./heavy.mjs" }]),
  });
  const host = await startHost({ dir: space.dir });
  try {
    await host.settle();
    await host.sampleMemory();
    const heavy = host.status().find((plugin) => plugin.id === "heavy");
    assert.ok(heavy?.usage, "heavy plugin reports usage");
    assert.equal(typeof heavy.usage.heapBytes, "number");
    assert.ok(heavy.usage.heapBytes > 512 * 1024, `expected sampled heap > 512 KiB, got ${heavy.usage.heapBytes}`);
    const info = host.info();
    assert.equal(typeof info.externalBytes, "number");
    assert.equal(typeof info.arrayBuffersBytes, "number");
  } finally {
    await host.stop();
    space.remove();
  }
});

test("MemorySampler shares the underlying V8 session across concurrent samplers cleanly", async () => {
  const first = new MemorySampler();
  const second = new MemorySampler();
  assert.equal(await first.start(), true);
  assert.equal(await second.start(), true);
  await first.stop();
  const result = await second.sample([]);
  assert.ok(result instanceof Map);
  await second.stop();
});
