import { assert, createTestHost, test } from "@fuyu/plugin-base/testing";
import { timersV1, type Timer } from "@fuyu/plugin-services";
import { COUNTDOWN_MS, METHODS, TOPICS } from "../src/timers.ts";

function countdown(at: number): Timer {
  return { id: "t1", kind: "countdown", durationMs: 60_000, elapsedMs: 0, runningSince: at, alerted: false };
}

test("the start button on the island starts a 25 minute countdown", async (t) => {
  const host = await createTestHost();
  t.after(() => host.stop());
  host.provide(timersV1, {
    list: () => ({ timers: [], at: host.clock.now() }),
    start: () => ({ timer: countdown(host.clock.now()) }),
  });
  await host.idle();
  host.expectStatus("running");

  await host.call(METHODS.start);
  host.expectCalled(timersV1, "start", { kind: "countdown", durationMs: COUNTDOWN_MS });
});

test("while a timer runs the windows get it every second, and the ticking stops with it", async (t) => {
  const host = await createTestHost();
  t.after(() => host.stop());
  const at = host.clock.now();
  const timers = host.provide(timersV1, { list: () => ({ timers: [countdown(at)], at }) });
  await host.idle();
  const sent = () => host.published.filter((message) => message.topic === TOPICS.timers).length;
  assert.equal(sent(), 1);

  await host.clock.advance(3000);
  assert.equal(sent(), 4);

  timers.emit("changed", { timers: [], at: at + 3000 });
  await host.idle();
  host.expectPublished(TOPICS.timers, { timers: [] });
  assert.equal(host.clock.pending(), 0, "no timer is left once nothing runs");
});
