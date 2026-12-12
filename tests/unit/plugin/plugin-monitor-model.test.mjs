import assert from "node:assert/strict";
import test from "node:test";
import { cpuShare, filterMonitorRows, formatHeapLabel, monitorRowId, heapRatio, heapShare, hostMemorySegments, cpuPercentOf, heaviestRow, isIssueRow, resourceCount, significantHeapGrowth, sortMonitorRows, summarizeMonitorRows } from "../../../src/desktop/ui/windows/settings/pluginMonitorModel.ts";

const usage = (overrides = {}) => ({ cpuMs: 0, calls: 0, applyMs: null, timers: 0, listeners: 0, services: 0, clients: 0, errors: 0, ...overrides });

const ROWS = [
  { id: "@fuyu/weather", name: "Weather", builtin: false, dot: "ok", label: "Running", usage: usage({ cpuMs: 420, applyMs: 8.5, timers: 1, listeners: 2, services: 1, clients: 1, heapBytes: 4 * 1024 * 1024, heapDeltaBytes: 1.5 * 1024 * 1024 }) },
  { id: "@fuyu/flaky", name: "Flaky", builtin: false, dot: "bad", label: "Failed", usage: usage({ cpuMs: 12, applyMs: 45, errors: 3, heapBytes: 64 * 1024 }) },
  { id: "agents", name: "AI Agents", builtin: true, dot: "ok", label: "Running", usage: usage({ cpuMs: 900, applyMs: 1.2, timers: 2, listeners: 4, services: 1, heapBytes: 8 * 1024 * 1024 }) },
  { id: "todos", name: "To-dos", builtin: true, dot: "off", label: "Off" },
];

test("summarizeMonitorRows counts plugins, built-ins, running items, issues and peak CPU", () => {
  assert.deepEqual(summarizeMonitorRows(ROWS), {
    total: 4,
    running: 2,
    plugins: 2,
    builtins: 2,
    issues: 1,
    maxCpuMs: 900,
    maxHeapBytes: 8 * 1024 * 1024,
    totalErrors: 3,
    totalCpuMs: 1332,
  });
  assert.equal(isIssueRow({ id: "x", name: "X", builtin: false, dot: "ok", label: "Running", usage: usage({ errors: 1 }) }), true);
  assert.equal(isIssueRow({ id: "x", name: "X", builtin: false, dot: "bad", label: "Failed" }), true);
  assert.equal(resourceCount(ROWS[0].usage), 5);
  assert.equal(resourceCount(undefined), null);
});

test("filterMonitorRows narrows by scope and case-insensitive name or ID", () => {
  assert.deepEqual(filterMonitorRows(ROWS, "plugins", "").map((r) => r.id), ["@fuyu/weather", "@fuyu/flaky"]);
  assert.deepEqual(filterMonitorRows(ROWS, "builtins", "").map((r) => r.id), ["agents", "todos"]);
  assert.deepEqual(filterMonitorRows(ROWS, "issues", "").map((r) => r.id), ["@fuyu/flaky"]);
  assert.deepEqual(filterMonitorRows(ROWS, "all", "FUYU/WEA").map((r) => r.id), ["@fuyu/weather"]);
  assert.deepEqual(filterMonitorRows(ROWS, "builtins", "agent").map((r) => r.id), ["agents"]);
  assert.deepEqual(filterMonitorRows(ROWS, "all", "@fuyu/todo").map((r) => r.id), ["todos"]);
});

test("monitorRowId shows built-in modules under the @fuyu/ scope and leaves plugin IDs as they are", () => {
  assert.deepEqual(ROWS.map(monitorRowId), ["@fuyu/weather", "@fuyu/flaky", "@fuyu/agents", "@fuyu/todos"]);
});

test("sortMonitorRows ranks problems first, then the biggest memory, and keeps unmeasured rows last on metric sorts", () => {
  assert.deepEqual(sortMonitorRows(ROWS, "default", "desc").map((r) => r.id), ["@fuyu/flaky", "agents", "@fuyu/weather", "todos"]);
  assert.deepEqual(sortMonitorRows(ROWS, "cpu", "desc").map((r) => r.id), ["agents", "@fuyu/weather", "@fuyu/flaky", "todos"]);
  assert.deepEqual(sortMonitorRows(ROWS, "cpu", "asc").map((r) => r.id), ["@fuyu/flaky", "@fuyu/weather", "agents", "todos"]);
  assert.deepEqual(sortMonitorRows(ROWS, "apply", "desc").map((r) => r.id), ["@fuyu/flaky", "@fuyu/weather", "agents", "todos"]);
  assert.deepEqual(sortMonitorRows(ROWS, "resources", "desc").map((r) => r.id), ["agents", "@fuyu/weather", "@fuyu/flaky", "todos"]);
  assert.deepEqual(sortMonitorRows(ROWS, "memory", "desc").map((r) => r.id), ["agents", "@fuyu/weather", "@fuyu/flaky", "todos"]);
  assert.deepEqual(sortMonitorRows(ROWS, "memory", "asc").map((r) => r.id), ["@fuyu/flaky", "@fuyu/weather", "agents", "todos"]);
  assert.deepEqual(sortMonitorRows(ROWS, "name", "asc").map((r) => r.id), ["agents", "@fuyu/flaky", "todos", "@fuyu/weather"]);
});

test("ratio and share helpers clamp safely to valid bounds", () => {
  assert.equal(cpuShare(450, 900), 0.5);
  assert.equal(cpuShare(undefined, 900), 0);
  assert.equal(cpuShare(100, 0), 0);
  assert.equal(heapShare(4 * 1024 * 1024, 8 * 1024 * 1024), 0.5);
  assert.equal(heapShare(null, 8 * 1024 * 1024), 0);
  assert.equal(formatHeapLabel(null, "< 0.1 MB", (v) => `${v}`), "–");
  assert.equal(formatHeapLabel(32 * 1024, "< 0.1 MB", (v) => `${v}`), "< 0.1 MB");
  assert.equal(formatHeapLabel(2 * 1024 * 1024, "< 0.1 MB", (v) => `${(v / 1024 / 1024).toFixed(1)} MB`), "2.0 MB");
  assert.equal(significantHeapGrowth(512 * 1024), null);
  assert.equal(significantHeapGrowth(2 * 1024 * 1024), 2 * 1024 * 1024);
  assert.equal(heapRatio(25, 100), 0.25);
  assert.equal(heapRatio(150, 100), 1);
  assert.equal(heapRatio(10, 0), 0);
  assert.deepEqual(hostMemorySegments(30, 20, 100), { heapPct: 30, externalPct: 20 });
  assert.deepEqual(hostMemorySegments(80, 50, 100), { heapPct: 80, externalPct: 20 });
});

test("the module table shows CPU as a share of all modules and finds the module holding the most memory", () => {
  assert.equal(cpuPercentOf(420, 1332).toFixed(1), "31.5");
  assert.equal(cpuPercentOf(0, 1332), 0);
  assert.equal(cpuPercentOf(undefined, 1332), null);
  assert.equal(cpuPercentOf(5, 0), 0);
  assert.equal(heaviestRow(ROWS).id, "agents");
  assert.equal(heaviestRow([ROWS[3]]), null);
});
