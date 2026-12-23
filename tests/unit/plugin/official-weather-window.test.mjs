import assert from "node:assert/strict";
import { test } from "node:test";
import { renderSlot } from "../../../packages/plugin-base/src/testing/index.mjs";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/weather/src/config.ts";
import { METHODS, TOPICS } from "../../../plugins/v3/official/weather/src/types.ts";
import { loadWindowPart } from "./windowPart.mjs";

const CITY = { id: "c1", query: "杭州", name: "杭州", region: "浙江", country: "中国", latitude: 30.27, longitude: 120.15 };
const LOADING = "正在获取天气…";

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
  const failed = { ...base, problem: { kind: "offline", reason: "no route" }, updatedAt: 2 };
  const view = await openWidget(t, { [METHODS.getState]: () => failed, [METHODS.refresh]: () => ({ ...base, forecast, primaryForecast: forecast, updatedAt: 4 }) });
  assert.ok(view.text().includes("没能获取天气"), view.text());
  assert.ok(!view.text().includes(LOADING));
  assert.ok(view.html().includes("no route"));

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
  await view.emit(TOPICS.state, { ...base, forecast, primaryForecast: forecast, problem: { kind: "offline", reason: "no route" }, updatedAt: 5 });
  assert.ok(view.text().includes("9°"), view.text());
  assert.ok(!view.text().includes("没能获取天气"));
});

test("the weather widget keeps showing that it is loading when the answer to Retry comes too late", async (t) => {
  let giveUp;
  const late = new Promise((_resolve, reject) => { giveUp = reject; });
  const failed = { ...base, problem: { kind: "offline", reason: "no route" }, updatedAt: 2 };
  const view = await openWidget(t, { [METHODS.getState]: () => failed, [METHODS.refresh]: () => late });
  await view.click("button");
  await view.emit(TOPICS.state, { ...failed, loading: true, updatedAt: 3 });
  giveUp(new Error("refresh got no answer in 10000 ms"));
  await view.idle();
  assert.ok(view.text().includes(LOADING), view.text());
  assert.equal(view.find("button"), null, "nothing starts a second round while the host is still fetching");
  await view.emit(TOPICS.state, { ...failed, updatedAt: 4 });
  assert.ok(view.text().includes("没能获取天气"));
  assert.ok(!view.html().includes("10000 ms"), "the host's own reason replaces the timeout");
});
