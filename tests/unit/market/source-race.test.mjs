import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { mock, test } from "node:test";
import { MAX_RACING, PATIENT_MS, PAUSED_MS, raceSources, SILENT_MS, SLOW_BYTES, WATCH_MS } from "../../../src/desktop/ui/features/updater/host/sourceRace.mjs";

const shared = JSON.parse(readFileSync(new URL("../../fixtures/source-race.json", import.meta.url), "utf8"));
const STEP_MS = 50;

test("the race uses the waits and the limits written in the shared cases", () => {
  assert.equal(SILENT_MS, shared.silentMs);
  assert.equal(MAX_RACING, shared.maxRacing);
  assert.equal(WATCH_MS, shared.watchMs);
  assert.equal(SLOW_BYTES, shared.slowKbPerSecond * 1024);
  assert.equal(PATIENT_MS, shared.patientMs);
  assert.equal(PAUSED_MS, shared.pausedMs);
});

for (const item of shared.cases) {
  test(`shared case: ${item.name}`, async () => {
    mock.timers.enable({ apis: ["setTimeout", "Date"], now: 0 });
    try {
      const launches = [];
      const cancelled = [];
      const tries = new Map();
      const attempt = (source, lane) => {
        const turn = tries.get(source.name) ?? 0;
        tries.set(source.name, turn + 1);
        launches.push([source.name, Date.now()]);
        let ended = false;
        lane.signal.addEventListener("abort", () => {
          if (!ended) cancelled.push(source.name);
        });
        return new Promise((resolve, reject) => {
          for (const [at, what] of item.sources[source.name][turn]) {
            setTimeout(() => {
              if (lane.signal.aborted) return;
              if (what === "moved") lane.moved();
              else if (what.endsWith(" KB")) lane.received(Number.parseInt(what, 10) * 1024);
              else if (what === "claim") assert.equal(lane.claim(), true);
              else if (what === "fail") {
                ended = true;
                reject(new Error("failed"));
              }
              else {
                if (what === "missing") lane.missing();
                resolve(source.name);
              }
            }, at);
          }
        });
      };
      const sources = shared.order.filter((name) => item.sources[name]).map((name) => ({ name, prefix: name === shared.direct ? "" : `https://${name}/` }));
      let result = null;
      let endedAt = null;
      void raceSources(sources, attempt, { hedge: item.hedge !== false }).then((value) => {
        result = value;
        endedAt = Date.now();
      });
      for (let ms = 0; ms <= 120_000 && !result; ms += STEP_MS) {
        await new Promise((resolve) => setImmediate(resolve));
        if (!result) mock.timers.tick(STEP_MS);
      }
      await new Promise((resolve) => setImmediate(resolve));
      assert.ok(result, "the race ended");
      assert.equal(result.ok ? result.source.name : null, item.expect.winner);
      assert.equal(endedAt, item.expect.at);
      assert.deepEqual(launches, item.expect.launches);
      assert.deepEqual(cancelled.sort(), [...item.expect.cancelled].sort());
    } finally {
      mock.timers.reset();
    }
  });
}
