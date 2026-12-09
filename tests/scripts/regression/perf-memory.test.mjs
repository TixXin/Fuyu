import assert from "node:assert/strict";
import { test } from "node:test";
import { compareSummaries, formatComparisonMarkdown } from "../../../scripts/perf/compare-memory.mjs";
import { formatMarkdown, parseCsv, summarizeRows } from "../../../scripts/perf/summarize-memory.mjs";

const MB = 1024 * 1024;

function buildSampleCsv() {
  const lines = ["time,elapsedSeconds,pid,kind,privateBytes,workingSetBytes,handles,gdi,user"];
  for (let i = 0; i < 6; i++) {
    const elapsed = i * 3600;
    const stamp = `2026-12-07T0${i}:00:00`;
    lines.push(`${stamp},${elapsed},100,island,${(30 + i * 2) * MB},${(60 + i) * MB},${900 + i * 5},${50 + i},${110 + i}`);
    lines.push(`${stamp},${elapsed},200,gpu-process,${120 * MB},${90 * MB},800,12,20`);
    lines.push(`${stamp},${elapsed},300,renderer,${80 * MB},${120 * MB},500,0,0`);
    lines.push(`${stamp},${elapsed},400,plugin-host,${45 * MB},${55 * MB},300,0,0`);
  }
  lines.push("2026-12-07T06:00:00,21600,100");
  return lines.join("\n");
}

test("parseCsv skips truncated trailing rows and clamps negative GUI counts", () => {
  const csv = [
    "time,elapsedSeconds,pid,kind,privateBytes,workingSetBytes,handles,gdi,user",
    "2026-12-07T00:00:00,0,10,island,1048576,2097152,100,-1,-1",
    "truncated,row",
  ].join("\n");
  const rows = parseCsv(csv);
  assert.equal(rows.length, 1);
  assert.equal(rows[0].gdi, 0);
  assert.equal(rows[0].user, 0);
});

test("summarizeRows computes slopes, shares, half-run trends, and markdown tables", () => {
  const rows = parseCsv(buildSampleCsv());
  const summary = summarizeRows(rows, { productVersion: "0.3.16-beta.9", stopReason: "completed" });
  assert.equal(summary.sampleCount, 6);
  assert.equal(summary.durationHours, 5);
  assert.equal(summary.metrics.privateBytes.byKind.island.slopePerHour, 2);
  assert.equal(summary.metrics.privateBytes.byKind.island.secondHalfSlope, 2);
  assert.equal(summary.metrics.gdi.total.slopePerHour, 1);
  assert.ok(summary.metrics.privateBytes.byKind["plugin-host"].endSharePct > 10);

  const md = formatMarkdown(summary);
  assert.match(md, /版本 0\.3\.16-beta\.9/);
  assert.match(md, /\| plugin-host \| 1 \|/);
  assert.match(md, /\| \*\*合计\*\* \| 4 \|/);
  assert.match(md, /后半段\/小时/);
});

function buildExtendedCsv({ privateOffsetMb = 0, gpuMb = 40, handleOffset = 0, threadOffset = 0, cpuStep = 1.5 } = {}) {
  const lines = ["time,elapsedSeconds,pid,kind,privateBytes,workingSetBytes,handles,gdi,user,threads,cpuSeconds,gpuBytes"];
  for (let i = 0; i < 6; i++) {
    const elapsed = i * 3600;
    const stamp = `2026-12-08T0${i}:00:00`;
    lines.push(`${stamp},${elapsed},100,island,${(30 + privateOffsetMb + i) * MB},${(60 + i) * MB},${900 + handleOffset},50,110,${24 + threadOffset},${(i * cpuStep).toFixed(1)},${10 * MB}`);
    lines.push(`${stamp},${elapsed},200,gpu-process,${110 * MB},${90 * MB},700,12,20,18,${(i * 0.5).toFixed(1)},${gpuMb * MB}`);
  }
  return lines.join("\n");
}

test("extended 12-column CSV summarizes GPU memory, threads, and CPU time", () => {
  const summary = summarizeRows(parseCsv(buildExtendedCsv({ gpuMb: 48 })));
  assert.equal(summary.metrics.gpuBytes.total.end, 58);
  assert.equal(summary.metrics.threads.total.end, 42);
  assert.equal(summary.metrics.cpuSeconds.total.end, 10);
  const md = formatMarkdown(summary);
  assert.match(md, /### GPU 专用内存（MB）/);
  assert.match(md, /### 线程（个）/);
  assert.match(md, /### 累计 CPU 时间（秒）/);
});

test("compareSummaries passes within budget, flags regressions, and handles legacy 9-column CSVs", () => {
  const baseline = summarizeRows(parseCsv(buildExtendedCsv()));
  const better = summarizeRows(parseCsv(buildExtendedCsv({ privateOffsetMb: -5, gpuMb: 36 })));
  const ok = compareSummaries(baseline, better);
  assert.equal(ok.passed, true);
  assert.equal(ok.violations.length, 0);
  assert.match(formatComparisonMarkdown(ok), /PASS/);

  const regressed = summarizeRows(parseCsv(buildExtendedCsv({ privateOffsetMb: 45, gpuMb: 90, handleOffset: 300 })));
  const failed = compareSummaries(baseline, regressed);
  assert.equal(failed.passed, false);
  assert.deepEqual(
    failed.violations.map((item) => item.id).sort(),
    ["gpuBytes.end", "handles.end", "privateBytes.end"],
  );
  const report = formatComparisonMarkdown(failed, { baseline: "base.csv", candidate: "cand.csv" });
  assert.match(report, /FAIL/);
  assert.match(report, /GPU 专用内存（结束）/);

  const legacyBase = summarizeRows(parseCsv(buildSampleCsv()));
  const legacyCompare = compareSummaries(legacyBase, legacyBase);
  assert.equal(legacyCompare.passed, true);
  assert.equal(legacyCompare.rows.some((row) => row.id.startsWith("gpuBytes")), false);
});
