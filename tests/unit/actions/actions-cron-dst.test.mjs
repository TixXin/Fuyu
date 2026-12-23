import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { test } from "node:test";

const SCHEDULE = new URL("../../../src/desktop/ui/features/actions/schedule.ts", import.meta.url).href;
const PROBE = `
const { nextOccurrences, prevOccurrence } = await import(${JSON.stringify(SCHEDULE)});
const text = (ms) => {
  if (ms === null) return null;
  const pad = (value) => String(value).padStart(2, "0");
  const at = new Date(ms);
  return pad(at.getMonth() + 1) + "-" + pad(at.getDate()) + " " + pad(at.getHours()) + ":" + pad(at.getMinutes()) + " " + -at.getTimezoneOffset() / 60;
};
const answers = JSON.parse(process.argv[1]).map(([ask, expr, when, count]) => {
  const trigger = { kind: "cron", expr };
  return ask === "prev" ? text(prevOccurrence(trigger, Date.parse(when))) : nextOccurrences(trigger, Date.parse(when), count).map(text);
});
console.log(JSON.stringify(answers));
`;

function askIn(zone, questions) {
  const run = spawnSync(process.execPath, ["--input-type=module", "-e", PROBE, JSON.stringify(questions)], { env: { ...process.env, TZ: zone }, encoding: "utf8", timeout: 20_000 });
  assert.equal(run.error, undefined, `${zone}: ${run.error?.message}`);
  assert.equal(run.status, 0, run.stderr);
  return JSON.parse(run.stdout);
}

test("on the day clocks go forward, the last cron time is found and never lies ahead", () => {
  assert.deepEqual(
    askIn("America/New_York", [
      ["prev", "30 18 * * *", "2027-03-14T08:00:00-04:00"],
      ["prev", "0 0 * * *", "2027-03-14T16:00:00-04:00"],
      ["prev", "0 9 * * 1-5", "2027-03-14T12:00:00-04:00"],
      ["prev", "30 3 * * *", "2027-03-14T03:10:00-04:00"],
      ["prev", "15 1 * * *", "2027-03-14T03:00:00-04:00"],
    ]),
    ["03-13 18:30 -5", "03-14 00:00 -5", "03-12 09:00 -5", "03-13 03:30 -5", "03-14 01:15 -5"],
  );
  assert.deepEqual(askIn("Europe/Berlin", [["prev", "0 9 * * *", "2027-03-28T07:00:00+02:00"]]), ["03-27 09:00 1"]);
});

test("a cron time that is skipped when clocks go forward runs once, at the time that exists", () => {
  assert.deepEqual(
    askIn("America/New_York", [
      ["next", "30 2 * * *", "2027-03-13T12:00:00-05:00", 3],
      ["next", "0 2,3 * * *", "2027-03-14T00:00:00-05:00", 2],
      ["next", "*/30 * * * *", "2027-03-14T01:00:00-05:00", 4],
      ["prev", "30 2 * * *", "2027-03-14T12:00:00-04:00"],
    ]),
    [
      ["03-14 03:30 -4", "03-15 02:30 -4", "03-16 02:30 -4"],
      ["03-14 03:00 -4", "03-15 02:00 -4"],
      ["03-14 01:30 -5", "03-14 03:00 -4", "03-14 03:30 -4", "03-14 04:00 -4"],
      "03-14 03:30 -4",
    ],
  );
});

test("the hour that repeats when clocks go back runs once", () => {
  assert.deepEqual(
    askIn("America/New_York", [
      ["next", "30 1 * * *", "2027-11-07T00:00:00-04:00", 2],
      ["next", "*/30 * * * *", "2027-11-07T01:10:00-05:00", 2],
      ["prev", "30 1 * * *", "2027-11-07T01:45:00-05:00"],
      ["prev", "*/30 * * * *", "2027-11-07T01:10:00-05:00"],
    ]),
    [["11-07 01:30 -4", "11-08 01:30 -5"], ["11-07 02:00 -5", "11-07 02:30 -5"], "11-07 01:30 -4", "11-07 01:30 -4"],
  );
});

test("without a clock change, month ends, leap days and impossible dates are as before", () => {
  assert.deepEqual(
    askIn("Asia/Shanghai", [
      ["next", "0 9 31 * *", "2027-03-31T09:00:00+08:00", 2],
      ["next", "0 0 29 2 *", "2027-03-01T00:00:00+08:00", 1],
      ["prev", "0 0 29 2 *", "2027-03-01T00:00:00+08:00"],
      ["next", "0 0 31 2 *", "2027-03-01T00:00:00+08:00", 1],
      ["prev", "0 0 31 2 *", "2027-03-01T00:00:00+08:00"],
      ["next", "0 12 1 * 1", "2027-03-01T12:00:00+08:00", 2],
    ]),
    [["05-31 09:00 8", "07-31 09:00 8"], ["02-29 00:00 8"], "02-29 00:00 8", [], null, ["03-08 12:00 8", "03-15 12:00 8"]],
  );
});
