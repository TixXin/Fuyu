import assert from "node:assert/strict";
import { readFileSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { measureRestart, measureStartup, nextTick, pluginsYml, sampleCount, soak } from "../../../scripts/plugins-v3/measure-host.mjs";
import { fit, parseCsv, trend } from "../../../scripts/plugins-v3/measure-trend.mjs";
import { CSV_HEADER, csvRow, median, parseBytes, parseFootprint, parseLinuxStatus, toMB } from "../../../scripts/plugins-v3/measure-memory.mjs";

test("memory readings are parsed from footprint, PowerShell and /proc", () => {
  assert.equal(parseFootprint("Auxiliary data:\n    phys_footprint: 12126008 B\n    phys_footprint_peak: 12126008 B\n"), 12126008);
  assert.throws(() => parseFootprint("Footprint: 12 MB"), /no phys_footprint/);
  assert.equal(parseBytes("28672000\r\n"), 28672000);
  assert.throws(() => parseBytes(""), /not a byte count/);
  assert.equal(parseLinuxStatus("Name:\tnode\nVmRSS:\t   30000 kB\n"), 30000 * 1024);
});

test("medians, megabytes and CSV rows come out as the report expects", () => {
  assert.equal(median([3, 1, 2]), 2);
  assert.equal(median([4, 1, 2, 3]), 2.5);
  assert.equal(median([]), null);
  assert.equal(toMB(28 * 1048576 + 104858), 28.1);
  assert.equal(CSV_HEADER, "at,elapsed_s,memory_mb,ping_ms,host_pid,restarts\n");
  assert.equal(csvRow({ at: 0, elapsedS: 60.4, bytes: 1048576, pingMs: 1, pid: 42, restarts: 0 }), "1970-01-01T00:00:00.000Z,60,1,1,42,0\n");
  assert.equal(csvRow({ at: 0, elapsedS: 0, bytes: null, pingMs: null, pid: 42, restarts: 1 }), "1970-01-01T00:00:00.000Z,0,,,42,1\n");
});

test("the configuration lists one empty plugin per slot and can disable some", () => {
  assert.equal(pluginsYml(0), "[]\n");
  assert.equal(pluginsYml(0, new Set(), 1), "- id: busy-0\n  name: ./plugins/busy-0.mjs\n");
  assert.equal(pluginsYml(2, new Set([1])), "- id: empty-0\n  name: ./plugins/empty-0.mjs\n- id: empty-1\n  name: ./plugins/empty-1.mjs\n  disabled: true\n");
});

test("the trend of a soak skips the warm-up and fits a line through the rest", () => {
  assert.equal(fit([[0, 1], [1, 3], [2, 5]]), 2);
  assert.equal(fit([[0, 1]]), null);
  let csv = CSV_HEADER;
  for (let minute = 0; minute <= 240; minute += 1) {
    const mb = minute < 10 ? 20 + minute : 30 + (minute % 2) * 0.2;
    csv += csvRow({ at: minute * 60000, elapsedS: minute * 60, bytes: minute === 100 ? null : mb * 1048576, pingMs: minute === 50 ? 7 : 1, pid: 1, restarts: 0 });
  }
  const rows = parseCsv(csv);
  assert.equal(rows.length, 241);
  const result = trend(rows);
  assert.equal(result.samples, 240);
  assert.equal(result.missing, 1);
  assert.equal(result.hours, 4);
  assert.equal(result.minMB, 30);
  assert.equal(result.maxMB, 30.2);
  assert.ok(Math.abs(result.slopeMBPerHour) < 0.05, JSON.stringify(result));
  assert.equal(result.maxPingMs, 7);
  assert.equal(result.restarts, 0);
});

test("a supervisor that polls notices an exit at its next tick, and at once without polling", () => {
  assert.equal(nextTick(0, 5, 0, 0.5), 5);
  assert.equal(nextTick(0, 5, 1000, 0.25), 250);
  assert.equal(nextTick(0, 300, 1000, 0.25), 1250);
});

test("a soak takes one sample at the start and one per interval up to and including its last minute", () => {
  assert.equal(sampleCount(0.02, 0.5), 3);
  assert.equal(sampleCount(0.05, 1), 4);
  assert.equal(sampleCount(480, 60), 481);
  assert.equal(sampleCount(0.7, 60), 1);
});

test("startup, restart and soak each run against the real host", async () => {
  const [empty, two] = await measureStartup({ counts: [0, 2], rounds: 1, settleMs: 0, samples: 1, everyMs: 0, node: process.execPath });
  assert.equal(empty.plugins, 0);
  assert.equal(two.plugins, 2);
  assert.ok(two.readyMedianMs > 0 && two.memoryMedianMB > 5, JSON.stringify(two));
  const restart = await measureRestart({ count: 1, rounds: 1, pollMs: 0, node: process.execPath });
  assert.equal(restart.runs.length, 1);
  assert.ok(restart.runs[0].totalMs >= restart.runs[0].readyMs);
  const dir = mkdtempSync(join(tmpdir(), "measure-soak-"));
  try {
    const out = join(dir, "soak.csv");
    await soak({ count: 1, minutes: 0.02, everyS: 0.5, churnS: 0, out, node: process.execPath });
    const rows = readFileSync(out, "utf8").trim().split("\n");
    assert.equal(rows[0], CSV_HEADER.trim());
    assert.ok(rows.length >= 3, rows.join("\n"));
    assert.match(rows[1], /^\d{4}-\d\d-\d\dT[^,]+,0,[\d.]+,\d+,\d+,0$/);
    const busy = await soak({ count: 0, busy: 1, minutes: 0.05, everyS: 1, churnS: 0, out, node: process.execPath });
    assert.equal(busy.restarts, 0);
    assert.ok(busy.busyTicks[0] >= 1, JSON.stringify(busy));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
