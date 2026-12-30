import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, afterEach, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createTestHost } from "../../../packages/plugin-base/src/testing/index.mjs";
import { build, check } from "../../../packages/plugin-cli/src/index.mjs";
import { axisTicks, isSessionTime, looksLikeHoliday, nextOpenAt, tradingClock, tradingMinute } from "../../../plugins/v3/official/stock/src/market.ts";
import { METHODS, displayCode, formatCount, formatPercent, normalizeSettings, sampleStocks } from "../../../plugins/v3/official/stock/src/model.ts";
import { parseEastmoney, parseEastmoneyTrend, parseSearch, parseTencent, parseTencentMinute, tencentSymbol } from "../../../plugins/v3/official/stock/src/sources.ts";
import { buildTrendSeries } from "../../../plugins/v3/official/stock/src/trendSeries.ts";
import { tallyQuotes, widgetPlan } from "../../../plugins/v3/official/stock/src/widgetLayout.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/stock", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-stock-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const realNow = Date.now;
afterEach(() => {
  Date.now = realNow;
});

const EASTMONEY_BODY = JSON.stringify({
  rc: 0,
  data: {
    total: 4,
    diff: [
      { f2: 1464.73, f3: -0.69, f4: -10.11, f12: "600519", f13: 1, f14: "贵州茅台", f124: 1795657545 },
      { f2: 338.4, f3: 0.3, f4: 1.0, f12: "00700", f13: 116, f14: "腾讯控股", f124: 1795657546 },
      { f2: 355.58, f3: 0.43, f4: 1.51, f12: "AAPL", f13: 105, f14: "苹果", f124: 1795640400 },
      { f2: "-", f3: "-", f4: "-", f12: "000002", f13: 0, f14: "万科A", f124: 1795600000 },
    ],
  },
});

const TENCENT_BODY = [
  'v_sh600519="1~贵州茅台~600519~1464.02~1474.84~1470.00~6038~2900~3135~1464.00~2~1463.97~5~1463.94~6~1463.70~2~1463.56~1~1464.73~4~1465.06~2~1465.09~1~1465.10~10~1465.11~1~~20261126094539~-10.82~-0.73~1470.00";',
  'v_hk00700="100~腾讯控股~00700~341.000~337.400~344.800~1527668.0~0~0~341.000~0~0~0~0~0~0~0~0~0~341.000~0~0~0~0~0~0~0~0~0~1527668.0~2026/11/26 09:30:40~3.600~1.07~345.800";',
  'v_usAAPL="200~苹果~AAPL.OQ~355.58~354.07~353.48~54285255~0~0~354.90~80~0~0~0~0~0~0~0~0~355.20~40~0~0~0~0~0~0~0~0~~2026-11-25 16:00:02~1.51~0.43~356.75";',
].join("\n");

const at = (iso) => Date.parse(iso);

test("Eastmoney batch quotes: ids join market and code, a suspended stock has no price instead of a zero", () => {
  const quotes = Object.fromEntries(parseEastmoney(EASTMONEY_BODY).map((quote) => [quote.id, quote]));
  assert.deepEqual(quotes["1.600519"], { id: "1.600519", price: 1464.73, change: -10.11, percent: -0.69, time: 1795657545000 });
  assert.equal(quotes["116.00700"].price, 338.4);
  assert.equal(quotes["105.AAPL"].percent, 0.43);
  assert.deepEqual(quotes["0.000002"], { id: "0.000002", price: null, change: null, percent: null, time: 1795600000000 });
  assert.deepEqual(parseEastmoney(JSON.stringify({ rc: 0, data: null })), []);
});

test("Tencent fallback reads the numbers after the code, and its local times land on the right instant", () => {
  const ids = ["1.600519", "116.00700", "105.AAPL"];
  const quotes = Object.fromEntries(parseTencent(TENCENT_BODY, ids).map((quote) => [quote.id, quote]));
  assert.deepEqual(quotes["1.600519"], {
    id: "1.600519",
    price: 1464.02,
    change: -10.82,
    percent: -0.73,
    time: at("2026-11-26T09:45:39+08:00"),
    open: 1470,
    high: 1470,
    preClose: 1474.84,
  });
  assert.equal(quotes["116.00700"].time, at("2026-11-26T09:30:40+08:00"));
  assert.equal(quotes["116.00700"].percent, 1.07);
  assert.equal(quotes["105.AAPL"].time, at("2026-11-25T16:00:02-05:00"));
  assert.equal(quotes["105.AAPL"].change, 1.51);
  const shifted = TENCENT_BODY.replace("1~贵州茅台~600519", "1~贵州~茅台~600519");
  assert.equal(parseTencent(shifted, ids).find((quote) => quote.id === "1.600519").price, 1464.02);
});

test("quote ids map to Tencent symbols and readable codes", () => {
  assert.equal(tencentSymbol("1.600519"), "sh600519");
  assert.equal(tencentSymbol("0.000001"), "sz000001");
  assert.equal(tencentSymbol("0.830799"), "bj830799");
  assert.equal(tencentSymbol("116.00700"), "hk00700");
  assert.equal(tencentSymbol("106.BRK_B"), "usBRK.B");
  assert.equal(tencentSymbol("124.HSTECH"), null);
  assert.equal(displayCode({ id: "1.600519", code: "600519", name: "", kind: "" }), "SH600519");
  assert.equal(displayCode({ id: "116.00700", code: "00700", name: "", kind: "" }), "HK00700");
  assert.equal(formatPercent(-0.7), "−0.70%");
  assert.equal(formatPercent(1.5), "+1.50%");
});

const minuteBody = (code, rows, preClose) => JSON.stringify({ data: { [code]: { data: { data: rows }, qt: { [code]: ["1", "", "", "", preClose] } } } });

test("the intraday axis is fixed to each market's trading hours with the lunch break folded", () => {
  assert.deepEqual(axisTicks("cn").map((tick) => [tick.at, tick.label]), [[0, "09:30"], [60, "10:30"], [120, "11:30/13:00"], [180, "14:00"], [240, "15:00"]]);
  assert.deepEqual([axisTicks("hk").at(-1), axisTicks("us").at(-1)], [{ at: 330, label: "16:00" }, { at: 390, label: "16:00" }]);
  assert.deepEqual(axisTicks("other"), []);
  assert.equal(tradingMinute("cn", 9 * 60 + 15), 0);
  assert.equal(tradingMinute("cn", 12 * 60), 120);
  assert.equal(tradingMinute("cn", 13 * 60 + 1), 121);
  assert.equal(tradingMinute("cn", 15 * 60 + 30), 240);
  assert.equal(tradingClock("cn", 120), "11:30");
  assert.equal(tradingClock("cn", 121), "13:01");
});

test("Tencent minutes turn running totals into 5-minute volume bars colored by their own move", () => {
  const rows = ["0930 10.00 100 1", "0931 10.10 150 1", "0936 10.05 400 1", "1130 10.05 500 1", "1300 10.05 500 1", "1301 10.20 560 1"];
  const series = parseTencentMinute(minuteBody("sh600519", rows, "9.90"), "1.600519", "sh600519");
  assert.equal(series.preClose, 9.9);
  assert.equal(series.span, 240);
  assert.deepEqual(series.minutes, [0, 1, 6, 120, 121]);
  assert.deepEqual(series.points, [10, 10.1, 10.05, 10.05, 10.2]);
  assert.equal(series.volumes.length, 48);
  assert.deepEqual([series.volumes[0], series.volumes[1], series.volumes[23], series.volumes[24]], [150, 250, 100, 60]);
  assert.deepEqual([series.moves[0], series.moves[1], series.moves[23], series.moves[24]], [1, -1, 0, 1]);
  assert.equal(series.volumes[47], 0, "the rest of the day stays empty");
  const star = parseTencentMinute(minuteBody("sh688981", ["0930 100 5000 1", "0931 101 20000 1"], "99"), "1.688981", "sh688981");
  assert.equal(star.volumes[0], 200, "STAR market totals come in shares and are shown in lots");
  assert.equal(parseTencentMinute(minuteBody("sh600519", ["0930 10 1 1"], "9.9"), "1.600519", "sh600519"), null);
});

test("Eastmoney trends move Beijing time to the exchange's clock and keep per-minute volumes", () => {
  const trends = ["2026-12-29 22:30,344.25,100", "2026-12-29 22:36,344.70,50", "2026-12-30 05:00,343.40,70"];
  const us = parseEastmoneyTrend(JSON.stringify({ data: { preClose: 343.76, trends } }), "105.AAPL");
  assert.deepEqual(us.minutes, [0, 6, 390]);
  assert.deepEqual([us.volumes[0], us.volumes[1], us.volumes.at(-1)], [100, 50, 70]);
  const summer = parseEastmoneyTrend(JSON.stringify({ data: { trends: ["2026-07-15 21:30,1,1", "2026-07-16 04:00,2,1"] } }), "105.AAPL");
  assert.deepEqual(summer.minutes, [0, 390]);
});

test("a full day keeps every volume while the line is thinned out, and unknown markets spread evenly", () => {
  const samples = Array.from({ length: 121 }, (_, index) => ({ clock: 570 + index, price: 10 + index / 100, volume: 2 }));
  const series = buildTrendSeries("1.600519", null, samples);
  assert.equal(series.points.length, 64);
  assert.equal(series.points.at(-1), 11.2);
  assert.equal(series.volumes.reduce((total, volume) => total + volume, 0), 242);
  const other = buildTrendSeries("100.NDX", null, samples);
  assert.equal(other.span, 120);
  assert.equal(formatCount(441_883_803, true), "4.42亿");
  assert.equal(formatCount(41_678, true), "4.17万");
  assert.equal(formatCount(20_697_101, false), "20.7M");
  assert.equal(formatCount(950, false), "950");
});

test("search results keep the quote id, skip duplicates and rows without one", () => {
  const body = JSON.stringify({
    QuotationCodeTable: {
      Data: [
        { Code: "00700", Name: "腾讯控股", QuoteID: "116.00700", SecurityTypeName: "港股" },
        { Code: "00700", Name: "腾讯控股", QuoteID: "116.00700", SecurityTypeName: "港股" },
        { Code: "X", Name: "broken", QuoteID: "" },
      ],
    },
  });
  assert.deepEqual(parseSearch(body), [{ id: "116.00700", code: "00700", name: "腾讯控股", kind: "港股" }]);
  assert.deepEqual(parseSearch(JSON.stringify({ QuotationCodeTable: { Data: null } })), []);
});

test("trading hours follow each exchange's own clock, lunch breaks, weekends and US daylight saving", () => {
  assert.equal(isSessionTime("cn", at("2026-11-26T10:00:00+08:00")), true);
  assert.equal(isSessionTime("cn", at("2026-11-26T12:00:00+08:00")), false);
  assert.equal(isSessionTime("cn", at("2026-11-28T10:00:00+08:00")), false);
  assert.equal(isSessionTime("hk", at("2026-11-26T16:05:00+08:00")), true);
  assert.equal(isSessionTime("us", at("2026-07-15T09:45:00-04:00")), true);
  assert.equal(isSessionTime("us", at("2026-11-25T09:45:00-05:00")), true);
  assert.equal(isSessionTime("us", at("2026-11-25T16:30:00-05:00")), false);
  assert.equal(nextOpenAt(new Set(["cn"]), at("2026-11-27T15:30:00+08:00")), at("2026-11-30T09:15:00+08:00"));
  assert.equal(nextOpenAt(new Set(["us"]), at("2026-11-26T10:00:00+08:00")), at("2026-11-26T09:30:00-05:00"));
});

test("a weekday whose quotes are still from yesterday half an hour after the open counts as a holiday", () => {
  const yesterday = [{ id: "1.600519", price: 1, change: 0, percent: 0, time: at("2026-11-25T15:00:00+08:00") }];
  assert.equal(looksLikeHoliday("cn", at("2026-11-26T09:30:00+08:00"), yesterday), false);
  assert.equal(looksLikeHoliday("cn", at("2026-11-26T10:00:00+08:00"), yesterday), true);
  const today = [{ ...yesterday[0], time: at("2026-11-26T09:59:00+08:00") }];
  assert.equal(looksLikeHoliday("cn", at("2026-11-26T10:00:00+08:00"), today), false);
});

test("settings keep valid stocks only, without duplicates, and fall back to defaults", () => {
  const settings = normalizeSettings({
    stocks: [{ id: "1.600519", name: "贵州茅台" }, { id: "1.600519" }, { id: "nope" }, null],
    refreshSeconds: 7,
    colorScheme: "greenUp",
    layout: "tiles",
  });
  assert.deepEqual(settings.stocks, [{ id: "1.600519", code: "600519", name: "贵州茅台", kind: "" }]);
  assert.equal(settings.refreshSeconds, 30);
  assert.equal(settings.colorScheme, "greenUp");
  assert.equal(settings.layout, "tiles");
  assert.equal(settings.showInBar, true);
  assert.equal(normalizeSettings({ layout: "unknown" }).layout, "split");
  assert.equal(normalizeSettings({}).layout, "split");
});

test("offline keeps the last quotes and backs off; with every market closed nothing is scheduled until the open", async (t) => {
  Date.now = () => at("2026-11-26T10:00:00+08:00");
  const built = await build(PLUGIN_DIR, { official: true, allowExperimental: true, outDir: join(scratch, "built") });
  const host = await createTestHost({ plugin: built.outDir, fetch: () => new Response(EASTMONEY_BODY, { status: 200 }) });
  t.after(() => host.stop());
  host.expectStatus("running");
  const nextDelay = () => host.clock.timers().reduce((last, timer) => (timer.id > last.id ? timer : last)).delay;

  let state = await host.call(METHODS.getState);
  assert.equal(state.settings.sample, true);
  assert.ok(state.settings.stocks.length > 0);
  for (const stock of [...state.settings.stocks]) {
    if (stock.id !== "1.600519") await host.call(METHODS.removeStock, { id: stock.id });
  }
  state = await host.call(METHODS.refresh);
  assert.equal(state.settings.sample, false);
  assert.equal(state.status, "live");
  assert.equal(state.quotes["1.600519"].price, 1464.73);
  assert.equal(nextDelay(), 30_000);
  assert.equal(host.clock.pending(), 1, "a refresh replaces the scheduled one");
  assert.ok(host.fetch.requests.every((request) => new URL(request.url).hostname.endsWith("eastmoney.com") || new URL(request.url).hostname.endsWith("gtimg.cn")));

  await host.idle();
  const countBeforeOffline = host.fetch.requests.length;
  host.fetch.fallback(() => {
    throw new TypeError("fetch failed");
  });
  await host.clock.advance(30_000);
  state = await host.call(METHODS.getState);
  assert.equal(state.status, "offline", "the scheduled refresh ran on the fake clock and failed");
  assert.equal(state.quotes["1.600519"].price, 1464.73);
  assert.equal(nextDelay(), 60_000);
  state = await host.call(METHODS.refresh);
  assert.equal(nextDelay(), 120_000);

  assert.ok(host.fetch.requests.length > countBeforeOffline, "the offline refreshes did try");
  Date.now = () => at("2026-11-27T15:30:00+08:00");
  state = await host.call(METHODS.refresh);
  assert.equal(state.status, "closed");
  assert.equal(state.quotes["1.600519"].price, 1464.73);
  assert.equal(nextDelay(), 300_000, "a failed refresh is retried even after the close");
  host.fetch.fallback(() => new Response(EASTMONEY_BODY, { status: 200 }));
  state = await host.call(METHODS.refresh);
  assert.equal(state.status, "closed");
  assert.equal(nextDelay(), 6 * 60 * 60_000);
  await host.idle();
  const countWhenClosed = host.fetch.requests.length;
  await host.clock.advance(6 * 60 * 60_000 - 1);
  assert.equal(host.fetch.requests.length, countWhenClosed, "nothing is fetched until the next open");
  assert.deepEqual(host.readJson("cache.json")?.quotes?.map((quote) => quote.id), ["1.600519"]);
});

test("panel widget plan adapts across s/m/w/l sizes, free resize and single-stock watchlists", () => {
  assert.deepEqual(widgetPlan(104, 104, 6), {
    mode: "compact",
    sideRows: 0,
    stripCards: 0,
    listRows: 0,
    showSpark: false,
    showCode: false,
  });
  assert.deepEqual(widgetPlan(232, 104, 6), {
    mode: "wide",
    sideRows: 2,
    stripCards: 0,
    listRows: 0,
    showSpark: false,
    showCode: true,
  });
  assert.deepEqual(widgetPlan(232, 120, 1), {
    mode: "wide",
    sideRows: 0,
    stripCards: 0,
    listRows: 0,
    showSpark: true,
    showCode: true,
  });
  assert.deepEqual(widgetPlan(488, 104, 6), {
    mode: "strip",
    sideRows: 0,
    stripCards: 3,
    listRows: 0,
    showSpark: true,
    showCode: true,
  });
  const tall = widgetPlan(248, 240, 6);
  assert.equal(tall.mode, "list");
  assert.equal(tall.listRows, 6);
  assert.equal(tall.showSpark, true);
  assert.equal(tall.showCode, true);

  assert.equal(widgetPlan(0, -10, 2).mode, "compact");
  assert.deepEqual(
    tallyQuotes(
      [
        { id: "1.600519", code: "600519", name: "贵州茅台", kind: "沪A" },
        { id: "116.00700", code: "00700", name: "腾讯控股", kind: "港股" },
        { id: "105.AAPL", code: "AAPL", name: "苹果", kind: "美股" },
        { id: "0.000002", code: "000002", name: "万科A", kind: "深A" },
      ],
      {
        "1.600519": { id: "1.600519", price: 1464.73, change: -10.11, percent: -0.69, time: null },
        "116.00700": { id: "116.00700", price: 338.4, change: 1.0, percent: 0.3, time: null },
        "105.AAPL": { id: "105.AAPL", price: 355.58, change: 0, percent: 0, time: null },
      },
    ),
    { up: 1, down: 1 },
  );
});

test("sample stocks localize names and market kinds for zh-CN and en", () => {
  const zh = sampleStocks(true);
  const en = sampleStocks(false);
  assert.equal(zh.length, en.length);
  assert.ok(zh.every((item) => /[\u4e00-\u9fff]/.test(item.name)));
  assert.ok(en.every((item) => !/[\u4e00-\u9fff]/.test(item.name) && !/[\u4e00-\u9fff]/.test(item.kind)));
});

test("the stock plugin passes the official market check with no warnings and declares island.widget/v1", async () => {
  const built = await build(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "widget-built") });
  assert.equal(built.manifest.version, "1.7.0");
  assert.ok(built.manifest.fuyu.provides.includes("fuyu.stock/v1"));
  assert.ok(built.manifest.fuyu.slots.includes("island.widget/v1"));
  const result = await check(PLUGIN_DIR, { official: true, market: true, allowExperimental: false });
  assert.deepEqual(result.errors, []);
  assert.deepEqual(result.warnings, []);
});
