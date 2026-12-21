import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { validateViewDocument } from "@fuyu/plugin-view";
import { macosWidgetsV1 } from "@fuyu/plugin-services";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { buildMacosWeatherView } from "../../../plugins/v3/official/weather/src/macosWidget.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-macos-widgets-bridge-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function writeTestPlugin(root, slug, { surfaces, commands = [{ id: "refresh", title: { "zh-CN": "刷新", en: "Refresh" } }], hostCode }) {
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
    handle(method, fn) {
      handlers.set(method, fn);
    },
    notify() {},
    async call(method, params) {
      calls.push([method, params]);
      if (method === "pluginKernel.macosWidgetSetView") {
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
  const state = {
    config: {
      cities: [{ id: "beijing", name: "北京", region: "北京", country: "中国", latitude: 39.9, longitude: 116.4, timezone: "Asia/Shanghai" }],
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
    place: { id: "beijing", name: "北京", region: "北京", country: "中国", latitude: 39.9, longitude: 116.4, timezone: "Asia/Shanghai" },
    primaryPlace: { id: "beijing", name: "北京", region: "北京", country: "中国", latitude: 39.9, longitude: 116.4, timezone: "Asia/Shanghai" },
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
  assert.equal(doc.actions?.[0]?.dispatch?.kind, "command");
  assert.equal(doc.actions?.[0]?.dispatch?.command, "refresh");
});

test("macos-widgets/v1 enforces surface declaration, command ownership and adapts 3 widget variants", async () => {
  const hostDir = join(scratch, "host");
  mkdirSync(hostDir, { recursive: true });

  const declaredDir = writeTestPlugin(scratch, "weather-card", {
    surfaces: ["macos-widget"],
    hostCode: `
      import { defineService } from "@fuyu/plugin-base/services";
      const macosWidgetsV1 = defineService("macos-widgets/v1", { methods: { setView: {}, removeView: {}, clear: {} }, events: {} });
      export const inject = ["clients", "commands", "macos-widgets/v1"];
      export function apply(ctx) {
        const widgets = ctx.services.get(macosWidgetsV1);
        ctx.commands.register("refresh", () => ({ refreshed: true }));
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

    await assert.rejects(
      () => host.ctx.clients.call("@ann/no-surface", "tryPush"),
      (err) => err?.code === "surface-undeclared",
    );

    await assert.rejects(
      () => host.ctx.clients.call("@ann/weather-card", "pushForeignCmd"),
      (err) => err?.code === "bad-params",
    );

    await assert.rejects(
      () => host.serviceHub.windowCall("service.call", { service: macosWidgetsV1.name, method: "setView", params: {} }, "island"),
      (err) => err?.code === "forbidden",
    );

    const pushed = await host.ctx.clients.call("@ann/weather-card", "pushValid");
    assert.equal(pushed.accepted, true);

    const setCall = rpc.calls.find(([method]) => method === "pluginKernel.macosWidgetSetView");
    assert.ok(setCall, "expected pluginKernel.macosWidgetSetView RPC call");
    assert.equal(setCall[1].pluginId, "@ann/weather-card");
    assert.equal(setCall[1].variants.small.block.items.length, 3);
    assert.equal(setCall[1].variants.medium.block.items.length, 4);
    assert.equal(setCall[1].variants.large.block.items.length, 8);
  } finally {
    await host.stop();
  }
});
