import assert from "node:assert/strict";
import test from "node:test";
import { coreUsage, formatPercent, gaugeFill, memoryLevel, memoryTrend, normalFootprintBytes, pushHistory, summarizeUsage } from "../../../src/desktop/ui/windows/settings/appUsage.ts";
import { shares, sparkGeometry } from "../../../src/desktop/ui/windows/settings/memorySpark.ts";

const MB = 1024 * 1024;
const process = (pid, kind, cpuMs, memoryMb) => ({ pid, kind, cpuMs, memoryBytes: memoryMb === null ? null : memoryMb * MB });

test("the first reading has memory but no CPU yet", () => {
  const summary = summarizeUsage(null, { at: 1000, processes: [process(1, "main", 500, 30), process(2, "webview", 900, 200)] });
  assert.equal(summary.cpuPercent, null);
  assert.equal(summary.count, 2);
  assert.equal(summary.memoryBytes, 230 * MB);
  assert.deepEqual(summary.groups.map((group) => [group.kind, group.count, group.cpuPercent]), [["main", 1, null], ["webview", 1, null], ["other", 0, null]]);
});

test("CPU is the time each process used between readings, as a share of one core", () => {
  const first = { at: 0, processes: [process(1, "main", 1000, 30), process(2, "webview", 5000, 150), process(3, "webview", 100, 90), process(4, "other", 50, 60)] };
  const second = { at: 2000, processes: [process(1, "main", 1040, 31), process(2, "webview", 5100, 151), process(3, "webview", 120, 90), process(4, "other", 50, 60)] };
  const summary = summarizeUsage(first, second);
  const byKind = Object.fromEntries(summary.groups.map((group) => [group.kind, group]));
  assert.equal(byKind.main.cpuPercent, 2);
  assert.equal(byKind.webview.cpuPercent, 6);
  assert.equal(byKind.webview.count, 2);
  assert.equal(byKind.other.cpuPercent, 0);
  assert.equal(summary.cpuPercent, 8);
  assert.equal(summary.memoryBytes, 332 * MB);
});

test("a process that just started or exited, or whose numbers went backwards, adds no CPU", () => {
  const first = { at: 0, processes: [process(1, "main", 1000, 30), process(9, "other", 400, 10)] };
  const second = { at: 1000, processes: [process(1, "main", 990, 30), process(5, "webview", 3000, 120), process(6, "other", null, null)] };
  const summary = summarizeUsage(first, second);
  assert.equal(summary.cpuPercent, 0);
  assert.equal(summary.memoryBytes, 150 * MB);
  assert.equal(summary.groups.find((group) => group.kind === "other").count, 1);
});

test("percentages keep one decimal under 10 and none above", () => {
  assert.equal(formatPercent(null), "–");
  assert.equal(formatPercent(6.44), "6.4%");
  assert.equal(formatPercent(23.6), "24%");
});

test("Fuyu's footprint counts the main program and plugin engine, never the web rendering processes", () => {
  const first = { at: 0, processes: [process(1, "main", 1000, 40), process(2, "webview", 5000, 150), process(3, "other", 300, 60)] };
  const second = { at: 2000, processes: [process(1, "main", 1040, 40), process(2, "webview", 5400, 150), process(3, "other", 320, 60)] };
  const core = coreUsage(summarizeUsage(first, second));
  assert.equal(core.memoryBytes, 100 * MB);
  assert.equal(core.mainBytes, 40 * MB);
  assert.equal(core.engineBytes, 60 * MB);
  assert.equal(core.cpuPercent, 3);
  assert.equal(coreUsage(null), null);
  assert.equal(coreUsage(summarizeUsage(null, { at: 0, processes: [process(2, "webview", 1, 100)] })), null);
});

test("the memory trace keeps only the newest readings, and only a steady climb counts as rising", () => {
  const mb = (values) => values.map((value) => value * MB);
  assert.deepEqual(pushHistory([1, 2, 3], 4, 3), [2, 3, 4]);
  assert.equal(memoryTrend(mb([100, 101, 100, 101, 100, 101])), "steady");
  assert.equal(memoryTrend(mb([100, 100, 115, 115, 130, 130])), "rising");
  assert.equal(memoryTrend(mb([130, 130, 115, 115, 100, 100])), "falling");
  assert.equal(memoryTrend(mb([173, 173, 609, 450, 344, 344])), "wavy", "a spike that came back down is not a climb");
  assert.equal(memoryTrend(mb([100, 200])), "steady", "too few readings to tell");
});

test("the footprint is judged against what the release build normally uses", () => {
  const normal = normalFootprintBytes(false);
  assert.equal(normal, 200 * MB);
  assert.equal(normalFootprintBytes(true), 250 * MB);
  assert.equal(memoryLevel(150 * MB, normal), "normal");
  assert.equal(memoryLevel(200 * MB, normal), "normal");
  assert.equal(memoryLevel(344 * MB, normal), "high");
  assert.equal(memoryLevel(401 * MB, normal), "veryHigh");
  assert.equal(gaugeFill(0, normal), 0);
  assert.equal(gaugeFill(300 * MB, normal), 0.5, "the dial spans three times the normal amount");
  assert.equal(gaugeFill(2000 * MB, normal), 1);
});

test("the legend splits the footprint by share and the chart starts at zero with room for the normal line", () => {
  assert.deepEqual(shares([30, 70]), [0.3, 0.7]);
  assert.deepEqual(shares([0, 0]), [0, 0]);
  const spark = sparkGeometry([10, 20, 15], 300, 90, 60);
  assert.equal(spark.last.x, 300);
  assert.equal(spark.yOf(0), 90);
  assert.ok(spark.last.y > 0 && spark.last.y < 90);
  assert.equal(spark.min, 10);
  assert.equal(spark.max, 20);
  const low = sparkGeometry([10, 12], 300, 90, 60, 200);
  assert.ok(low.yOf(200) > 0 && low.yOf(12) > 80, "small values sit low when the normal line sets the scale");
  assert.equal(sparkGeometry([], 300, 90, 60).last, null);
});
