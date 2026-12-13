import assert from "node:assert/strict";
import { test } from "node:test";
import "./phoneRuntime.mjs";

const { createRegistrar, RENEW_BEFORE_MS, RETRY_MS } = await import("../../../src/mobile/src/push/registrar.ts");

function rig({ answers = {} } = {}) {
  const clock = { now: 1_000_000 };
  const calls = [];
  const timers = [];
  const onlineIds = new Set(["a", "b"]);
  const registrar = createRegistrar({
    now: () => clock.now,
    schedule: (run, ms) => {
      const timer = { run, ms, live: true };
      timers.push(timer);
      return () => {
        timer.live = false;
      };
    },
    online: (id) => onlineIds.has(id),
    request: async (id, method, params) => {
      calls.push({ id, method, params });
      const answer = answers[`${id}:${method}`] ?? answers[method];
      if (typeof answer === "function") return answer(params);
      if (answer instanceof Error) throw answer;
      return answer ?? { registered: true, kinds: params.kinds, expiresAt: clock.now + 30 * 86_400_000 };
    },
  });
  const config = { platform: "apns", token: "tok-1234567890", environment: "sandbox", language: "zh", kinds: (id) => (id === "a" ? ["approval", "done", "error"] : ["approval"]) };
  return { registrar, calls, timers, clock, onlineIds, config };
}

const failure = (code) => Object.assign(new Error(code), { code });

test("each online computer is registered with the token, environment, language and its own switches", async () => {
  const { registrar, calls, config } = rig();
  registrar.configure(config);
  await registrar.syncAll(["a", "b"], true);
  assert.deepEqual(calls.map((item) => [item.id, item.method]), [["a", "push.register"], ["b", "push.register"]]);
  assert.deepEqual(calls[0].params, { platform: "apns", token: "tok-1234567890", environment: "sandbox", language: "zh", kinds: ["approval", "done", "error"] });
  assert.deepEqual(calls[1].params.kinds, ["approval"]);
  assert.equal(registrar.statusOf("a").state, "registered");
});

test("one computer failing does not stop the others, and each failure says why", async () => {
  const { registrar, config } = rig({ answers: { "a:push.register": failure("UNKNOWN_METHOD"), "b:push.register": { registered: false, reason: "NO_GATEWAY" } } });
  registrar.configure(config);
  await registrar.syncAll(["a", "b", "c"], true);
  assert.equal(registrar.statusOf("a").state, "unsupported");
  assert.equal(registrar.statusOf("b").state, "no-gateway");
  assert.equal(registrar.statusOf("c").state, "offline");
  const rejected = rig({ answers: { "push.register": failure("GATEWAY_REJECTED") } });
  rejected.registrar.configure(rejected.config);
  await rejected.registrar.sync("a", true);
  assert.equal(rejected.registrar.statusOf("a").state, "rejected");
  assert.equal(rejected.timers.length, 0);
});

test("a temporary failure is retried on a growing delay and then given up on until the next trigger", async () => {
  let fail = true;
  const { registrar, timers, calls, config } = rig({ answers: { "push.register": () => { if (fail) throw failure("GATEWAY_UNAVAILABLE"); return { registered: true, expiresAt: 9e12 }; } } });
  registrar.configure(config);
  await registrar.sync("a", true);
  assert.equal(registrar.statusOf("a").state, "failed");
  assert.equal(timers.at(-1).ms, RETRY_MS[0]);
  timers.at(-1).run();
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(timers.at(-1).ms, RETRY_MS[1]);
  fail = false;
  timers.at(-1).run();
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(registrar.statusOf("a").state, "registered");
  assert.equal(calls.length, 3);
});

test("a registration is repeated when the token, switches or connection change or it nears its end, and skipped otherwise", async () => {
  const { registrar, calls, clock, config } = rig();
  registrar.configure(config);
  await registrar.sync("a");
  await registrar.sync("a");
  assert.equal(calls.length, 1);
  await registrar.sync("a", true);
  assert.equal(calls.length, 2);
  registrar.configure({ ...config, token: "tok-changed-9999" });
  await registrar.sync("a");
  assert.equal(calls.length, 3);
  assert.equal(calls.at(-1).params.token, "tok-changed-9999");
  registrar.configure({ ...config, token: "tok-changed-9999", kinds: () => ["error"] });
  await registrar.sync("a");
  assert.deepEqual(calls.at(-1).params.kinds, ["error"]);
  const before = calls.length;
  await registrar.sync("a");
  assert.equal(calls.length, before);
  clock.now += 30 * 86_400_000 - RENEW_BEFORE_MS + 1000;
  await registrar.sync("a");
  assert.equal(calls.length, before + 1);
});

test("an offline computer is marked and registered again once it is back, and turning alerts off asks every online computer to forget", async () => {
  const { registrar, calls, onlineIds, config } = rig();
  registrar.configure(config);
  await registrar.syncAll(["a", "b"], true);
  onlineIds.delete("a");
  await registrar.sync("a");
  assert.equal(registrar.statusOf("a").state, "offline");
  assert.ok(registrar.statusOf("a").expiresAt);
  onlineIds.add("a");
  await registrar.sync("a");
  assert.equal(calls.filter((item) => item.id === "a").length, 2);
  await registrar.unregisterAll(["a", "b"]);
  assert.deepEqual(calls.slice(-2).map((item) => item.method), ["push.unregister", "push.unregister"]);
  assert.equal(registrar.statusOf("a"), undefined);
  registrar.configure(null);
  await registrar.sync("a");
  assert.equal(calls.length, 5);
});
