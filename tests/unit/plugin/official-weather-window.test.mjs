import assert from "node:assert/strict";
import { test } from "node:test";
import { renderSlot } from "../../../packages/plugin-base/src/testing/index.mjs";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/weather/src/config.ts";
import { METHODS, TOPICS } from "../../../plugins/v3/official/weather/src/types.ts";
import { loadWindowPart } from "./windowPart.mjs";

const CITY = { id: "c1", query: "杭州", name: "杭州", region: "浙江", country: "中国", latitude: 30.27, longitude: 120.15 };
const LOADING = "正在获取天气…";

const OFFLINE = {
  kind: "offline",
  failures: [
    { source: "nmc", kind: "noConnection", code: "dns-failed" },
    { source: "metno", kind: "noConnection", code: "timeout" },
  ],
};

const base = {
  config: { ...DEFAULT_CONFIG, cities: [CITY], activeCityId: CITY.id },
  activeCityId: CITY.id,
  place: null,
  forecast: null,
  aqi: null,
  fetchedAt: null,
  primaryPlace: null,
  primaryForecast: null,
  primaryAqi: null,
  sourceUsed: null,
  fallbackFrom: null,
  loading: false,
  problem: null,
  updatedAt: 1,
};
const forecast = {
  now: "2026-12-22T12:00",
  current: { temp: 9, feels: 8, humidity: 60, wind: 2, code: 0, day: 1, mm: 0 },
  hourly: [],
  daily: [{ date: "2026-12-22", code: 0, max: 12, min: 3, pop: 0 }],
  soon: [],
};

async function openWidget(t, calls) {
  const view = await renderSlot(await loadWindowPart("weather", "island.tsx"), { slot: "island.widget/v1", props: { width: 120, height: 120 }, calls });
  t.after(() => view.unmount());
  return view;
}

test("the weather widget says that fetching failed and lets the user try again", async (t) => {
  const failed = { ...base, problem: OFFLINE, updatedAt: 2 };
  const view = await openWidget(t, { [METHODS.getState]: () => failed, [METHODS.refresh]: () => ({ ...base, forecast, primaryForecast: forecast, updatedAt: 4 }) });
  assert.ok(view.text().includes("没连上网"), view.text());
  assert.ok(!view.text().includes(LOADING));

  await view.emit(TOPICS.state, { ...failed, loading: true, updatedAt: 3 });
  assert.ok(view.text().includes(LOADING), "a new attempt shows as loading");
  await view.emit(TOPICS.state, { ...failed, updatedAt: 3 });

  await view.click("button");
  assert.equal(view.calls.filter((call) => call.method === METHODS.refresh).length, 1);
  assert.ok(view.text().includes("9°"), view.text());
});

test("the weather widget names an unknown city, and keeps the last weather when a later refresh fails", async (t) => {
  const view = await openWidget(t, { [METHODS.getState]: () => ({ ...base, problem: { kind: "noPlace", city: "杭州" } }) });
  assert.ok(view.text().includes("没找到这个城市"), view.text());
  assert.ok(!view.text().includes("重试"), "trying again cannot find it either");
  await view.click(view.getByText("更换城市"));
  assert.ok(view.notes.some((note) => note.kind === "settings.open"));
  await view.emit(TOPICS.state, { ...base, forecast, primaryForecast: forecast, problem: OFFLINE, updatedAt: 5 });
  assert.ok(view.text().includes("9°"), view.text());
  assert.ok(!view.text().includes("没连上网"));
});

test("the weather widget keeps showing that it is loading when the answer to Retry comes too late", async (t) => {
  let giveUp;
  const late = new Promise((_resolve, reject) => { giveUp = reject; });
  const failed = { ...base, problem: OFFLINE, updatedAt: 2 };
  const view = await openWidget(t, { [METHODS.getState]: () => failed, [METHODS.refresh]: () => late });
  await view.click("button");
  await view.emit(TOPICS.state, { ...failed, loading: true, updatedAt: 3 });
  giveUp(new Error("refresh got no answer in 10000 ms"));
  await view.idle();
  assert.ok(view.text().includes(LOADING), view.text());
  assert.equal(view.find("button"), null, "nothing starts a second round while the host is still fetching");
  await view.emit(TOPICS.state, { ...failed, updatedAt: 4 });
  assert.ok(view.text().includes("没连上网"));
  assert.ok(!view.html().includes("10000 ms"), "the host's own reason replaces the timeout");
});

const TROUBLES = [
  { problem: OFFLINE, short: { "zh-CN": "没连上网", en: "No connection" }, sources: { "zh-CN": "中央气象台：没连上 (dns-failed)", en: "NMC China: no connection (dns-failed)" } },
  {
    problem: { kind: "unreachable", failures: [{ source: "open-meteo", kind: "noConnection", code: "ECONNREFUSED" }] },
    short: { "zh-CN": "连不上数据源", en: "Can't reach the source" },
    sources: { "zh-CN": "Open-Meteo：没连上 (ECONNREFUSED)", en: "Open-Meteo: no connection (ECONNREFUSED)" },
  },
  {
    problem: { kind: "blocked", failures: [{ source: "wttr", kind: "blocked", code: "undeclared-network" }] },
    short: { "zh-CN": "联网被拦下", en: "Request blocked" },
    sources: { "zh-CN": "wttr.in：被拦下 (undeclared-network)", en: "wttr.in: blocked (undeclared-network)" },
  },
  {
    problem: { kind: "failed", failures: [{ source: "metno", kind: "source", code: "HTTP 503" }] },
    short: { "zh-CN": "没能获取天气", en: "Couldn't get the weather" },
    sources: { "zh-CN": "MET Norway：数据源出错 (HTTP 503)", en: "MET Norway: source error (HTTP 503)" },
  },
];

test("the Weather page and the widget give the same reason in both languages, with every source on hover", async (t) => {
  const plugin = await loadWindowPart("weather", "island.tsx");
  for (const locale of ["zh-CN", "en"]) {
    for (const { problem, short, sources } of TROUBLES) {
      const calls = { [METHODS.getState]: () => ({ ...base, problem }) };
      const page = await renderSlot(plugin, { slot: "island.page/v1", locale, calls });
      const card = await renderSlot(plugin, { slot: "island.widget/v1", locale, props: { width: 120, height: 120 }, calls });
      t.after(() => { page.unmount(); card.unmount(); });
      const note = page.find(".fuyu-weather__note");
      const label = card.find(".fuyu-weather-widget span[title]");
      assert.equal(label.textContent, short[locale]);
      assert.ok(note.textContent.startsWith(short[locale]) && note.textContent.length > short[locale].length + 5, note.textContent);
      assert.equal(note.title, label.title);
      assert.ok(note.title.includes(sources[locale]), note.title);
    }
  }
});

test("the Weather page says the plugin did not answer in words, not with the raw error", async (t) => {
  const failed = { ...base, forecast, primaryForecast: forecast, updatedAt: 2 };
  const page = await renderSlot(await loadWindowPart("weather", "island.tsx"), {
    slot: "island.page/v1",
    calls: { [METHODS.getState]: () => failed, [METHODS.refresh]: () => Promise.reject(new Error("refresh got no answer in 10000 ms")) },
  });
  t.after(() => page.unmount());
  await page.click("button[aria-label='立即刷新']");
  assert.ok(page.find(".fuyu-weather__note").textContent.startsWith("没能获取天气"), page.text());
  assert.ok(!page.text().includes("10000 ms"), page.text());
});

test("a failed city search in settings gives the reason in words in both languages", async (t) => {
  const plugin = await loadWindowPart("weather", "settings.tsx");
  const blocked = { kind: "blocked", failures: [{ source: "Photon", kind: "blocked", code: "undeclared-network" }] };
  const cases = [
    [() => ({ results: [], problem: OFFLINE }), { "zh-CN": "没连上网，看看网络，再搜一次", en: "No connection. Check your network and search again." }],
    [() => ({ results: [], problem: blocked }), { "zh-CN": "联网被拦下", en: "Request blocked" }],
    [() => Promise.reject(new Error("searchCities got no answer in 10000 ms")), { "zh-CN": "没能搜索城市", en: "Couldn't search for cities" }],
  ];
  for (const locale of ["zh-CN", "en"]) {
    for (const [answer, expected] of cases) {
      const view = await renderSlot(plugin, { slot: "settings.section/v1", locale, calls: { [METHODS.getState]: () => base, [METHODS.searchCities]: answer } });
      t.after(() => view.unmount());
      await view.input("input[type='text'], input:not([type])", "杭州");
      await view.click(view.getByText(locale === "en" ? "Search" : "搜索"));
      assert.ok(view.text().includes(expected[locale]), view.text());
      assert.ok(!view.html().includes("10000 ms"));
      assert.ok(!view.text().includes(locale === "en" ? "No matching cities" : "没找到匹配的城市"), "a failed search is not an empty result");
    }
  }
});

test("a refresh that outlasts the window's wait still reads as loading, and only a silent plugin as no answer", async (t) => {
  const plugin = await loadWindowPart("weather", "island.tsx");
  const late = () => Promise.reject(Object.assign(new Error("plugin.call got no answer in 10000 ms"), { code: "timeout" }));
  const shown = { ...base, forecast, primaryForecast: forecast, updatedAt: 2 };
  let refreshed = false;
  let silent = false;
  const page = await renderSlot(plugin, {
    slot: "island.page/v1",
    calls: {
      [METHODS.getState]: () => (refreshed && silent ? late() : { ...shown, loading: refreshed, updatedAt: refreshed ? 3 : 2 }),
      [METHODS.refresh]: () => { refreshed = true; return late(); },
    },
  });
  t.after(() => page.unmount());
  await page.click("button[aria-label='立即刷新']");
  assert.ok(page.text().includes(LOADING), page.text());
  assert.equal(page.find(".fuyu-weather__note"), null, page.text());
  await page.emit(TOPICS.state, { ...shown, updatedAt: 4 });
  silent = true;
  await page.click("button[aria-label='立即刷新']");
  assert.ok(page.find(".fuyu-weather__note").textContent.includes("天气插件没有回应"), page.text());
});

test("a failed Locate in settings gives the reason in words in both languages", async (t) => {
  const plugin = await loadWindowPart("weather", "settings.tsx");
  const failed = (kind) => ({ kind, failures: [{ source: "ipwho.is", kind: "source", code: "HTTP 503" }] });
  const cases = [
    [() => ({ place: null, problem: failed("offline") }), { "zh-CN": "没连上定位服务", en: "couldn't be reached" }],
    [() => ({ place: null, problem: failed("failed") }), { "zh-CN": "定位服务暂时出错", en: "had a problem" }],
    [() => Promise.reject(new Error("locateCity got no answer in 10000 ms")), { "zh-CN": "天气插件没有回应", en: "The plugin didn't answer" }],
  ];
  for (const locale of ["zh-CN", "en"]) {
    for (const [answer, expected] of cases) {
      const view = await renderSlot(plugin, { slot: "settings.section/v1", locale, calls: { [METHODS.getState]: () => base, [METHODS.locateCity]: answer } });
      t.after(() => view.unmount());
      await view.click(view.getByText(locale === "en" ? "Locate" : "定位"));
      assert.ok(view.text().includes(expected[locale]), view.text());
      assert.ok(!view.html().includes("10000 ms"));
    }
  }
});
