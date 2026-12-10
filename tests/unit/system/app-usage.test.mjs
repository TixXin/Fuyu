import assert from "node:assert/strict";
import test from "node:test";
import { formatPercent, summarizeUsage } from "../../../src/desktop/ui/windows/settings/appUsage.ts";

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
