import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { validateViewDocument } from "@fuyu/plugin-view";
import { macosWidgetsV1 } from "@fuyu/plugin-services";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { buildMacosWeatherView, shareOnMacosWidget } from "../../../plugins/v3/official/weather/src/macosWidget.ts";
import { fetchOpenMeteo } from "../../../plugins/v3/official/weather/src/openMeteo.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-macos-widgets-bridge-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function writeTestPlugin(
  root,
  slug,
  {
    surfaces,
    commands = [{ id: "refresh", title: { "zh-CN": "刷新", en: "Refresh" }, surfaces: ["macos-widget"] }],
    hostCode,
  },
) {
  const dir = join(root, slug);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "icon.svg"), '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"></svg>\n');
  writeFileSync(
    join(dir, "package.json"),
    JSON.stringify(
      {
        name: `@ann/${slug}`,
        version: "1.0.0",
        type: "module",
        license: "MIT",
        repository: `github:ann/${slug}`,
        engines: { fuyu: ">=0.3.11" },
        fuyu: {
          manifest: 1,
          displayName: { "zh-CN": "小组件测试", en: "Widget Test" },
          description: { "zh-CN": "测试 macOS 小组件桥", en: "Tests macOS widget bridge" },
          icon: "icon.svg",
          categories: ["information"],
          host: "host.mjs",
          inject: { required: ["clients", "commands"], optional: ["macos-widgets/v1"] },
          ...(surfaces ? { surfaces } : {}),
          commands,
        },
      },
      null,
      2,
    ),
  );
  writeFileSync(join(dir, "host.mjs"), hostCode);
  return dir;
}

function createFakeRpc() {
  const handlers = new Map();
  const calls = [];
  return {
    calls,
    handlers,
    setViewReply: null,
    handle(method, fn) {
      handlers.set(method, fn);
    },
    notify() {},
    async call(method, params) {
      calls.push([method, params]);
      if (method === "pluginKernel.macosWidgetSetView") {
        if (this.setViewReply) return this.setViewReply;
        return { accepted: true, cardKey: `ann__${params.cardId}`, reloaded: true };
      }
      if (method === "pluginKernel.macosWidgetRemoveView") {
        return { removed: true };
      }
      if (method === "pluginKernel.macosWidgetReconcile") {
        return { reconciled: true };
      }
      return {};
    },
  };
}

test("buildMacosWeatherView produces a valid fuyu-view/v1 card with hourly timeline and refresh command", () => {
  const bj = { id: "beijing", name: "北京", region: "北京", country: "中国", latitude: 39.9, longitude: 116.4, timezone: "Asia/Shanghai" };
  const state = {
    config: {
      cities: [bj],
      activeCityId: "beijing",
      units: "celsius",
      windUnit: "kmh",
      timeFormat: "24h",
      hours: 6,
      forecastDays: 7,
      refreshMinutes: 30,
      weatherSource: "auto",
      fallbackOnFailure: true,
      showFeelsLike: true,
      showPrecipProb: true,
      showHumidity: false,
      showWind: false,
      showSunUv: false,
      showAqi: false,
      showOnBar: true,
      barStyle: "icon-temp",
      rainAlert: false,
      rainLeadMinutes: 60,
      extremeAlert: false,
      quietHours: false,
      quietStart: "22:00",
      quietEnd: "07:00",
    },
    activeCityId: "beijing",
    place: bj,
    primaryPlace: bj,
    forecast: null,
    primaryForecast: {
      now: "2026-12-20T18:00",
      current: { temp: 22.4, feels: 21.1, humidity: 45, wind: 12, code: 0, day: 1, mm: 0 },
      hourly: [
        { time: "2026-12-20T19:00", temp: 20.2, code: 1, pop: 5, day: 0 },
        { time: "2026-12-20T20:00", temp: 19.0, code: 2, pop: 25, day: 0 },
        { time: "2026-12-20T21:00", temp: 18.1, code: 3, pop: 30, day: 0 },
      ],
      daily: [],
      soon: [],
    },
    aqi: null,
    primaryAqi: null,
    fetchedAt: 1_797_800_000_000,
    sourceUsed: "open-meteo",
    fallbackFrom: null,
    loading: false,
    problem: null,
    updatedAt: 1_797_800_000_000,
  };

  const doc = buildMacosWeatherView(state, "zh-CN", 1_797_800_000_000);
  const checked = validateViewDocument(doc);
  assert.equal(checked.ok, true, JSON.stringify(checked.errors));
  assert.equal(doc.id, "now");
  assert.ok(Array.isArray(doc.timeline) && doc.timeline.length === 3);
  assert.equal(doc.timeline[0].at, Date.UTC(2026, 11, 20, 11, 0, 0));
  assert.equal(doc.timeline[1].at, Date.UTC(2026, 11, 20, 12, 0, 0));
  assert.equal(doc.timeline[2].at, Date.UTC(2026, 11, 20, 13, 0, 0));
  assert.equal(doc.actions?.[0]?.dispatch?.kind, "command");
  assert.equal(doc.actions?.[0]?.dispatch?.command, "refresh");

  const nyPlace = { id: "nyc", name: "New York", region: "NY", country: "US", latitude: 40.71, longitude: -74.01, timezone: "America/New_York" };
  const nyDoc = buildMacosWeatherView(
    {
      ...state,
      activeCityId: "nyc",
      place: nyPlace,
      primaryPlace: nyPlace,
      primaryForecast: {
        ...state.primaryForecast,
        now: "2026-12-20T18:00",
        hourly: [
          { time: "2026-12-20T19:00", temp: 4.0, code: 1, pop: 10, day: 0 },
          { time: "2026-07-20T19:00", temp: 28.0, code: 0, pop: 0, day: 1 },
        ],
      },
    },
    "en",
    1_797_800_000_000,
  );
  assert.equal(nyDoc.timeline?.[0]?.at, Date.UTC(2026, 11, 21, 0, 0, 0));
  assert.equal(nyDoc.timeline?.[1]?.at, Date.UTC(2026, 6, 20, 23, 0, 0));
});

test("weather mock data source drives snapshot creation and skips non-darwin platforms without overhead", async () => {
  const mockFetcher = async () => ({
    ok: true,
    json: async () => ({
      utc_offset_seconds: 28_800,
      current: { time: "2026-12-20T18:00", temperature_2m: 16.4, apparent_temperature: 15.2, relative_humidity_2m: 40, weather_code: 0, is_day: 1, wind_speed_10m: 9, precipitation: 0 },
      hourly: { time: ["2026-12-20T18:00", "2026-12-20T19:00"], temperature_2m: [16.4, 15.0], precipitation_probability: [0, 25], weather_code: [0, 2], is_day: [1, 0], wind_speed_10m: [9, 10], uv_index: [1, 0] },
      daily: { time: ["2026-12-20"], weather_code: [0], temperature_2m_max: [18], temperature_2m_min: [8], precipitation_probability_max: [25] },
    }),
  });
  const beijing = { id: "bj", name: "北京", region: "北京", country: "中国", latitude: 39.9, longitude: 116.4, timezone: "Asia/Shanghai" };
  const forecast = await fetchOpenMeteo(beijing, "celsius", "best_match", mockFetcher, 1);
  let injectCalledOnWin = false;
  const noopPush = shareOnMacosWidget({ inject: () => { injectCalledOnWin = true; } }, () => ({}), "win32");
  noopPush({});
  assert.equal(injectCalledOnWin, false);

  const pushedPayloads = [];
  const baseState = {
    config: { cities: [beijing], activeCityId: "bj", units: "celsius", refreshMinutes: 30 },
    activeCityId: "bj",
    place: beijing,
    primaryPlace: beijing,
    forecast,
    primaryForecast: forecast,
    aqi: null,
    primaryAqi: null,
    fetchedAt: Date.now(),
    sourceUsed: "open-meteo",
    fallbackFrom: null,
    loading: false,
    problem: null,
    updatedAt: 1_797_800_000_000,
  };
  const pushDarwin = shareOnMacosWidget(
    {
      inject(_deps, cb) {
        cb({
          services: {
            get() {
              return {
                async setView(payload) {
                  pushedPayloads.push(payload);
                  return { accepted: true };
                },
              };
            },
          },
        });
      },
    },
    () => baseState,
    "darwin",
  );
  assert.equal(pushedPayloads.length, 1);
  assert.equal(pushedPayloads[0].cardId, "now");
  assert.equal(pushedPayloads[0].view.block.value, "16°");
  assert.equal(pushedPayloads[0].view.timeline[0].at, Date.UTC(2026, 11, 20, 10, 0, 0));
  assert.equal(pushedPayloads[0].view.timeline[1].at, Date.UTC(2026, 11, 20, 11, 0, 0));
  pushDarwin(baseState);
  assert.equal(pushedPayloads.length, 1);
});

test("macos-widgets/v1 enforces surface declaration, command ownership and adapts 3 widget variants", async () => {
  const hostDir = join(scratch, "host");
  mkdirSync(hostDir, { recursive: true });

  const declaredDir = writeTestPlugin(scratch, "weather-card", {
    surfaces: ["macos-widget"],
    commands: [
      { id: "refresh", title: { "zh-CN": "刷新", en: "Refresh" }, surfaces: ["macos-widget"] },
      { id: "wipeCache", title: { "zh-CN": "清缓存", en: "Wipe Cache" } },
    ],
    hostCode: `
      import { defineService } from "@fuyu/plugin-base/services";
      const macosWidgetsV1 = defineService("macos-widgets/v1", { methods: { setView: {}, removeView: {}, clear: {} }, events: {} });
      export const inject = ["clients", "commands", "macos-widgets/v1"];
      export function apply(ctx) {
        const widgets = ctx.services.get(macosWidgetsV1);
        let refreshRuns = 0;
        let wipeRuns = 0;
        ctx.commands.register("refresh", () => ({ refreshed: ++refreshRuns }));
        ctx.commands.register("wipeCache", () => ({ wiped: ++wipeRuns }));
        ctx.clients.handle("counts", () => ({ refreshRuns, wipeRuns }));
        ctx.clients.handle("pushValid", () => widgets.setView({
          cardId: "now",
          view: {
            protocol: "fuyu-view/v1",
            title: "Beijing",
            block: {
              type: "list",
              items: Array.from({ length: 8 }, (_, i) => ({ id: "h" + i, title: "Hour " + i })),
            },
            actions: [{ id: "refresh", title: "Refresh", dispatch: { kind: "command", command: "refresh" } }],
          },
        }));
        ctx.clients.handle("pushNonWidgetCmd", () => widgets.setView({
          cardId: "now",
          view: {
            protocol: "fuyu-view/v1",
            block: { type: "metric", value: "20°", label: "Beijing" },
            actions: [{ id: "wipe", title: "Wipe", dispatch: { kind: "command", command: "wipeCache" } }],
          },
        }));
        ctx.clients.handle("pushForeignCmd", () => widgets.setView({
          cardId: "now",
          view: {
            protocol: "fuyu-view/v1",
            block: { type: "metric", value: "20°", label: "Beijing" },
            actions: [{ id: "hijack", title: "Hijack", dispatch: { kind: "command", command: "undeclared.cmd" } }],
          },
        }));
      }
    `,
  });

  const undeclaredDir = writeTestPlugin(scratch, "no-surface", {
    surfaces: undefined,
    commands: [],
    hostCode: `
      import { defineService } from "@fuyu/plugin-base/services";
      const macosWidgetsV1 = defineService("macos-widgets/v1", { methods: { setView: {}, removeView: {}, clear: {} }, events: {} });
      export const inject = ["clients", "macos-widgets/v1"];
      export function apply(ctx) {
        const widgets = ctx.services.get(macosWidgetsV1);
        ctx.clients.handle("tryPush", () => widgets.setView({
          cardId: "now",
          view: { protocol: "fuyu-view/v1", block: { type: "metric", value: "1", label: "NoSurface" } },
        }));
      }
    `,
  });

  writeFileSync(
    join(hostDir, "plugins.yml"),
    JSON.stringify([
      { id: "@ann/weather-card", source: "dev", path: declaredDir },
      { id: "@ann/no-surface", source: "dev", path: undeclaredDir },
    ]),
  );

  const rpc = createFakeRpc();
  const host = await startHost({ dir: hostDir, appVersion: "0.4.0", rpc, memorySampling: false, enableWorkerPool: false });
  try {
    await host.settle();
    host.pluginMacosWidgets.platform = "win32";
    const winSkipped = await host.ctx.clients.call("@ann/weather-card", "pushValid");
    assert.equal(winSkipped.supported, false);
    assert.equal(rpc.calls.some(([method]) => method === "pluginKernel.macosWidgetSetView"), false);

    host.pluginMacosWidgets.platform = "darwin";

    await assert.rejects(
      () => host.ctx.clients.call("@ann/no-surface", "tryPush"),
      (err) => err?.code === "surface-undeclared",
    );

    await assert.rejects(
      () => host.ctx.clients.call("@ann/weather-card", "pushForeignCmd"),
      (err) => err?.code === "bad-params" || err?.code === "command-not-widget-declared",
    );

    await assert.rejects(
      () => host.ctx.clients.call("@ann/weather-card", "pushNonWidgetCmd"),
      (err) => err?.code === "command-not-widget-declared",
    );

    await assert.rejects(
      () => host.serviceHub.windowCall("service.call", { service: macosWidgetsV1.name, method: "setView", params: {} }, "island"),
      (err) => err?.code === "forbidden",
    );

    rpc.setViewReply = { supported: false, accepted: false };
    const disabled = await host.ctx.clients.call("@ann/weather-card", "pushValid");
    assert.deepEqual(disabled, { accepted: false, supported: false });
    const setCallsAfterDisabled = rpc.calls.filter(([method]) => method === "pluginKernel.macosWidgetSetView").length;
    assert.equal(setCallsAfterDisabled, 1);
    await host.ctx.clients.call("@ann/weather-card", "pushValid");
    assert.equal(rpc.calls.filter(([method]) => method === "pluginKernel.macosWidgetSetView").length, 1);
    rpc.setViewReply = null;
    host.pluginMacosWidgets.bridgeUnsupported = false;

    const pushed = await host.ctx.clients.call("@ann/weather-card", "pushValid");
    assert.equal(pushed.accepted, true);

    const setCall = rpc.calls.find(([method]) => method === "pluginKernel.macosWidgetSetView");
    assert.ok(setCall, "expected pluginKernel.macosWidgetSetView RPC call");
    assert.equal(setCall[1].pluginId, "@ann/weather-card");
    assert.equal(setCall[1].variants.small.block.items.length, 3);
    assert.equal(setCall[1].variants.medium.block.items.length, 4);
    assert.equal(setCall[1].variants.large.block.items.length, 8);

    const actionHandler = rpc.handlers.get("macosWidgetAction");
    assert.equal(typeof actionHandler, "function");
    await assert.rejects(
      () => actionHandler({ pluginId: "@ann/weather-card", command: "wipeCache" }),
      (err) => err?.code === "forbidden",
    );
    await actionHandler({ pluginId: "@ann/weather-card", command: "refresh" });
    const counts = await host.ctx.clients.call("@ann/weather-card", "counts");
    assert.deepEqual(counts, { refreshRuns: 1, wipeRuns: 0 });

    const beforeReconciles = rpc.calls.filter(([method]) => method === "pluginKernel.macosWidgetReconcile").length;
    const origGetTasks = host.ctx.loader.getTasks.bind(host.ctx.loader);
    let resolvePending;
    const pendingTask = new Promise((resolve) => {
      resolvePending = resolve;
    });
    host.ctx.loader.getTasks = () => [pendingTask];
    host.pluginMacosWidgets.lastInstalledKey = null;
    await host.pluginMacosWidgets.reconcileInstalled();
    assert.equal(rpc.calls.filter(([method]) => method === "pluginKernel.macosWidgetReconcile").length, beforeReconciles);
    host.ctx.loader.getTasks = origGetTasks;
    resolvePending();
  } finally {
    await host.stop();
  }
});
