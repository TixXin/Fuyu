import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { apply as alarm } from "../../../plugins/v3/official/alarm/src/host.ts";
import { METHODS as ALARM } from "../../../plugins/v3/official/alarm/src/model.ts";
import { apply as countdown } from "../../../plugins/v3/official/countdown/src/host.ts";
import { METHODS as COUNTDOWN } from "../../../plugins/v3/official/countdown/src/model.ts";
import { apply as issues } from "../../../plugins/v3/official/github-issues/src/host.ts";
import { METHODS as ISSUES } from "../../../plugins/v3/official/github-issues/src/model.ts";
import { apply as stock } from "../../../plugins/v3/official/stock/src/host.ts";
import { METHODS as STOCK } from "../../../plugins/v3/official/stock/src/model.ts";
import { apply as teleprompter } from "../../../plugins/v3/official/teleprompter/src/host.ts";
import { METHODS as TELEPROMPTER } from "../../../plugins/v3/official/teleprompter/src/model.ts";
import { apply as weather } from "../../../plugins/v3/official/weather/src/host.ts";
import { METHODS as WEATHER } from "../../../plugins/v3/official/weather/src/types.ts";
import { runOfficialHost } from "./officialHostHarness.mjs";

const scratch = mkdtempSync(join(tmpdir(), "official-sample-"));
const warn = console.warn;
before(() => {
  console.warn = () => {};
});
after(() => {
  console.warn = warn;
  rmSync(scratch, { recursive: true, force: true });
});

const PLUGINS = {
  countdown: [countdown, COUNTDOWN.restoreSample, "countdown.json", { items: [{ id: "mine", title: "Mine", date: "2027-05-01", pinned: true, kind: "custom" }] }, "items"],
  alarm: [alarm, ALARM.restoreSample, "alarms.json", { alarms: [{ id: "mine", time: "06:40", label: "Mine", days: [1], enabled: false, tone: "chime" }] }, "alarms"],
  stock: [stock, STOCK.restoreSample, "config.json", { stocks: [{ id: "1.600519", code: "600519", name: "Mine" }] }, "stocks"],
  "github-issues": [issues, ISSUES.restoreSample, "config.json", { repos: ["mine/repo"] }, "repos"],
  teleprompter: [teleprompter, TELEPROMPTER.restoreSample, "scripts.json", { scripts: [{ id: "mine", title: "Mine", body: "text", updatedAt: 1 }], activeId: "mine" }, "scripts"],
  weather: [weather, WEATHER.restoreSample, "config.json", { cities: [{ id: "mine", query: "Mine", name: "Mine", latitude: 1, longitude: 2 }], activeCityId: "mine" }, "cities"],
};

const offline = { http: { fetch: async () => Promise.reject(new Error("offline")) }, effect: () => {} };

for (const [name, [apply, method, fileName, mine, key]] of Object.entries(PLUGINS)) {
  test(`${name}: the sample button never replaces a list that just became readable`, async (t) => {
    const dataDir = join(scratch, name);
    const path = join(dataDir, fileName);
    mkdirSync(path, { recursive: true });
    const host = runOfficialHost(t, apply, { dataDir, extras: offline, services: { "messages/v1": { notify: async () => {} }, "reminders/v1": {} } });
    const content = JSON.stringify(mine);
    rmSync(path, { recursive: true });
    writeFileSync(path, content);
    const kept = () => {
      const [first, ...rest] = JSON.parse(readFileSync(path, "utf8"))[key];
      assert.deepEqual(rest, []);
      assert.equal(first.name ?? first.title ?? first.label ?? first, name === "github-issues" ? "mine/repo" : "Mine");
    };
    await assert.rejects(host.call(method), { code: "file-unreadable" });
    kept();
    await host.call(method);
    kept();
    assert.match(readFileSync(`${path}.bak`, "utf8"), /mine/i);
  });
}

test("alarm: a new alarm with its days is added to the list that just became readable", async (t) => {
  const dataDir = join(scratch, "alarm-days");
  const path = join(dataDir, "alarms.json");
  mkdirSync(path, { recursive: true });
  const host = runOfficialHost(t, alarm, { dataDir, extras: offline, services: { "messages/v1": { notify: async () => {} }, "reminders/v1": {} } });
  rmSync(path, { recursive: true });
  writeFileSync(path, JSON.stringify(PLUGINS.alarm[3]));
  await host.call(ALARM.add, { time: "09:10", label: "New", days: [2, 3], tone: "chime" });
  assert.deepEqual(JSON.parse(readFileSync(path, "utf8")).alarms.map((item) => [item.label, item.days]), [["Mine", [1]], ["New", [2, 3]]]);
});
