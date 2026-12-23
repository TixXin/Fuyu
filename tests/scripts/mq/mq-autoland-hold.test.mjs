import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { readAlert } from "../../../scripts/mq/autolandAlert.mjs";
import { holdCommand, openAlertRound } from "../../../scripts/mq/autolandHold.mjs";

const START = Date.parse("2026-12-22T11:00:00.000Z");
const HOUR = 3_600_000;

function dispatch(t, alert) {
  const dir = mkdtempSync(path.join(tmpdir(), "autoland-hold-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  if (alert) writeFileSync(path.join(dir, "land-alert.json"), JSON.stringify(alert));
  return dir;
}

function rounds(dir, hours) {
  const logs = [];
  const wakes = [];
  const wake = (_dir, message, summary, options) => {
    wakes.push({ message, summary, at: options.ref.at });
    return { ok: true, tried: [] };
  };
  const results = hours.map((hour) => openAlertRound(dir, readAlert(dir), { now: START + hour * HOUR, log: (line) => logs.push(line), wake }));
  return { logs, wakes, results };
}

test("holding the push always gets an end time, and resuming removes it", (t) => {
  const dir = dispatch(t);
  const quiet = { dir, now: START, log: () => {}, error: () => {} };
  assert.equal(holdCommand(["--hold", "等总管给上限"], quiet), 0);
  assert.equal(readAlert(dir).until, "2026-12-22T13:00:00.000Z");
  assert.equal(holdCommand(["--hold", "再等一批", "--hours", "5"], quiet), 0);
  assert.equal(readAlert(dir).until, "2026-12-22T16:00:00.000Z");
  assert.equal(holdCommand(["--resume"], quiet), 0);
  assert.equal(existsSync(path.join(dir, "land-alert.json")), false);
  for (const bad of [["--hold"], ["--hold", "--hours", "3"], ["--hold", "x", "--hours", "48"], ["--hold", "x", "--hours", "soon"], ["--resume", "now"]]) assert.equal(holdCommand(bad, quiet), 1, bad.join(" "));
});

test("holding or resuming never replaces the alert of a failed batch", (t) => {
  const failed = { kind: "failed", summary: "mq:verify 没过", batch: "a".repeat(40) };
  const dir = dispatch(t, failed);
  const quiet = { dir, now: START, log: () => {}, error: () => {} };
  assert.equal(holdCommand(["--hold", "x"], quiet), 1);
  assert.equal(holdCommand(["--resume"], quiet), 1);
  assert.deepEqual(readAlert(dir), failed);
});

test("an expired hold wakes the lander once per four hours and stays held", (t) => {
  const dir = dispatch(t);
  holdCommand(["--hold", "等复审"], { dir, now: START, log: () => {} });
  const { wakes, results } = rounds(dir, [1, 1.9, 2, 2.2, 5.9, 6.1]);
  assert.deepEqual(results.map((round) => round.reminded), [false, false, true, false, false, true]);
  assert.match(wakes[0].message, /--resume/);
  assert.equal(wakes[0].at, "2026-12-22T11:00:00.000Z");
  assert.equal(existsSync(path.join(dir, "land-alert.json")), true);
});

test("a hold written by hand without an end time expires after four hours; a failed batch never does", (t) => {
  const at = new Date(START).toISOString();
  assert.deepEqual(rounds(dispatch(t, { at, kind: "manual", summary: "推手按住" }), [3.9, 4]).results.map((round) => round.reminded), [false, true]);
  assert.equal(rounds(dispatch(t, { at, kind: "failed", summary: "挂了", batch: "b" }), [1, 30]).wakes.length, 0);
  assert.equal(rounds(dispatch(t, { summary: "没有时间" }), [30]).wakes.length, 0);
});

test("the same open alert is logged once an hour, a new one right away, and a dry run writes nothing", (t) => {
  const at = new Date(START).toISOString();
  const dir = dispatch(t, { at, kind: "failed", summary: "第一批挂了" });
  assert.equal(rounds(dir, [0, 0.2, 0.5, 0.9]).logs.length, 1);
  assert.equal(rounds(dir, [1.1]).logs.length, 1);
  writeFileSync(path.join(dir, "land-alert.json"), JSON.stringify({ at, kind: "failed", summary: "第二批挂了" }));
  assert.match(rounds(dir, [1.2]).logs[0], /第二批挂了/);
  const before = readFileSync(path.join(dir, "autoland-hold.json"), "utf8");
  const shown = [];
  openAlertRound(dir, readAlert(dir), { now: START + 2 * HOUR, dryRun: true, log: (line) => shown.push(line) });
  assert.equal(shown.length, 1);
  assert.equal(readFileSync(path.join(dir, "autoland-hold.json"), "utf8"), before);
});
