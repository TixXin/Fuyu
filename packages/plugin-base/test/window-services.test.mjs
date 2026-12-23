import assert from "node:assert/strict";
import { test } from "node:test";
import { createServiceProxy, createWindowServices, HostCallError } from "@fuyu/plugin-base/client";
import { defineService } from "@fuyu/plugin-base/services";

const echoV1 = defineService("demo.echo/v1", { methods: { echo: true, slow: { timeoutMs: 40 }, stream: { progress: true } }, events: { said: true, bell: true } });
const otherV1 = defineService("demo.other/v1", { methods: { ping: true } });

const echoImpl = (extra = {}) => ({
  echo: (params) => ({ text: params?.text ?? null }),
  slow: () => new Promise(() => {}),
  stream: (_params, caller) => {
    caller.progress(1);
    caller.progress(2);
    return "done";
  },
  ...extra,
});

function fakeHost(answer = () => ({ from: "host" })) {
  const calls = [];
  const proxy = createServiceProxy(async (method, params) => {
    calls.push({ method, params });
    if (method === "service.call") return answer(params);
    return true;
  });
  return { calls, proxy };
}

test("with no host, a service provided in the window answers callers in the same window", async () => {
  const services = createWindowServices();
  const provider = services.provide(echoV1, echoImpl(), { owner: "timer" });
  const echo = services.get(echoV1);
  assert.deepEqual(await echo.echo({ text: "hi" }), { text: "hi" });
  const chunks = [];
  assert.equal(await echo.stream({}, { onProgress: (chunk) => chunks.push(chunk) }), "done");
  assert.deepEqual(chunks, [1, 2]);
  assert.deepEqual(services.list(), [{ name: "demo.echo/v1", plugin: "timer", methods: ["echo", "slow", "stream"], events: ["said", "bell"] }]);
  assert.equal(services.has("demo.echo/v1"), true);
  const heard = [];
  const off = echo.on("said", (data) => heard.push(data));
  assert.equal(provider.emit("said", { n: 1 }), true);
  await off();
  provider.emit("said", { n: 2 });
  assert.deepEqual(heard, [{ n: 1 }]);
  assert.equal(services.listeners(), 0);
});

test("errors carry the host's codes", async () => {
  const services = createWindowServices();
  await assert.rejects(services.get(otherV1).ping(), (error) => error instanceof HostCallError && error.code === "not-ready" && error.data.service === "demo.other/v1");
  services.provide(echoV1, echoImpl({ echo: () => { throw Object.assign(new Error("nope"), { code: "empty-text", data: { why: 1 } }); } }));
  const echo = services.get(echoV1);
  await assert.rejects(echo.echo({}), { code: "empty-text", message: "nope", data: { why: 1 } });
  await assert.rejects(echo.slow(), { code: "timeout" });
  await assert.rejects(echo.slow(undefined, { timeoutMs: 5 }), (error) => error.code === "timeout" && error.data.timeoutMs === 5);
  services.provide(echoV1, echoImpl({ echo: () => Promise.reject(new Error("plain")) }));
  await assert.rejects(echo.echo({}), { code: "failed", message: "plain" });
  const narrow = defineService("demo.echo/v1", { methods: { gone: true } });
  await assert.rejects(services.get(narrow).gone(), { code: "no-method" });
  assert.throws(() => echo.on("shouted", () => {}), { code: "no-event" });
  assert.throws(() => services.provide(echoV1, { echo() {} }), /has no method slow/);
  assert.throws(() => services.get({ name: "bad", methods: {}, events: {} }), { code: "bad-params" });
});

test("a provider that goes away fails its pending calls with peer-gone, then callers get not-ready", async () => {
  const services = createWindowServices();
  const provider = services.provide(echoV1, echoImpl({ slow: () => new Promise(() => {}) }));
  const echo = services.get(echoV1);
  const pending = echo.slow(undefined, { timeoutMs: 1000 });
  await provider.dispose();
  await assert.rejects(pending, { code: "peer-gone" });
  await assert.rejects(echo.echo({}), { code: "not-ready" });
  assert.equal(provider.emit("said", {}), false);
  assert.deepEqual(services.list(), []);
});

test("while the owner is switched off, callers get not-ready, and it answers again once it is back on", async () => {
  const services = createWindowServices();
  const seen = [];
  services.watch((list) => seen.push(list.length));
  const provider = services.provide(echoV1, echoImpl({ slow: () => new Promise(() => {}) }), { owner: "translation" });
  const echo = services.get(echoV1);
  const pending = echo.slow(undefined, { timeoutMs: 1000 });
  services.setDisabledOwners(["translation"]);
  await assert.rejects(pending, { code: "peer-gone" });
  await assert.rejects(echo.echo({ text: "x" }), { code: "not-ready" });
  assert.equal(provider.emit("said", {}), false);
  assert.equal(services.has("demo.echo/v1"), false);
  assert.deepEqual(services.owned("translation"), { services: 1 });
  services.setDisabledOwners([]);
  assert.deepEqual(await echo.echo({ text: "x" }), { text: "x" });
  assert.deepEqual(seen, [1, 0, 1]);
});

test("a call this window cannot answer goes to the host, and the window's own provider comes first", async () => {
  const host = fakeHost((params) => ({ from: "host", method: params.method }));
  const services = createWindowServices();
  services.attach(host.proxy);
  const echo = services.get(echoV1);
  assert.deepEqual(await echo.echo({ text: "a" }), { from: "host", method: "echo" });
  const provider = services.provide(echoV1, echoImpl());
  assert.deepEqual(await echo.echo({ text: "b" }), { text: "b" });
  await provider.dispose();
  assert.deepEqual(await echo.echo({ text: "c" }), { from: "host", method: "echo" });
  assert.deepEqual(host.calls.filter((call) => call.method === "service.call").map((call) => call.params.params), [{ text: "a" }, { text: "c" }]);
  services.attach(null);
  await assert.rejects(echo.echo({}), { code: "not-ready" });
});

test("the host's errors come back with their codes", async () => {
  const host = fakeHost(() => {
    throw new HostCallError("not-ready", "the service demo.echo/v1 has no provider right now", { service: "demo.echo/v1" });
  });
  const services = createWindowServices({ remote: host.proxy });
  await assert.rejects(services.get(echoV1).echo({}), { code: "not-ready" });
});

test("listeners hear the window's provider and the host, and the host subscription follows attach", async () => {
  const host = fakeHost();
  const services = createWindowServices();
  const echo = services.get(echoV1);
  const heard = [];
  const off = echo.on("said", (data) => heard.push(data.n));
  services.attach(host.proxy);
  host.proxy.deliver({ service: "demo.echo/v1", event: "said", data: { n: 1 } });
  const provider = services.provide(echoV1, echoImpl());
  provider.emit("said", { n: 2 });
  await off();
  host.proxy.deliver({ service: "demo.echo/v1", event: "said", data: { n: 3 } });
  provider.emit("said", { n: 4 });
  assert.deepEqual(heard, [1, 2]);
  assert.deepEqual(host.calls.map((call) => call.method), ["service.on", "service.off"]);
});

test("watchers hear when the attached host updates its services or disconnects", () => {
  const host = fakeHost();
  const services = createWindowServices();
  let notifications = 0;
  const unwatch = services.watch(() => {
    notifications += 1;
  });
  services.attach(host.proxy);
  assert.equal(notifications, 1);
  host.proxy.update([{ name: "demo.echo/v1", plugin: "echo", methods: ["echo"], events: [] }]);
  assert.equal(notifications, 2);
  services.attach(null);
  assert.equal(notifications, 3);
  host.proxy.update([]);
  assert.equal(notifications, 3);
  unwatch();
});

test("events listed in localEvents stay local until the window provider yields or is replaced on the host", async () => {
  const host = fakeHost();
  const services = createWindowServices();
  const provider = services.provide(echoV1, echoImpl(), { owner: "agents", localEvents: ["said"] });
  services.attach(host.proxy);
  host.proxy.update([{ name: "demo.echo/v1", plugin: "agents", methods: ["echo", "slow", "stream"], events: ["said", "bell"] }]);

  const said = [];
  const bells = [];
  const offSaid = services.get(echoV1).on("said", (data) => said.push(data.n));
  const offBell = services.get(echoV1).on("bell", (data) => bells.push(data.n));

  assert.deepEqual(
    host.calls.map((call) => [call.method, call.params.event]),
    [["service.on", "bell"]],
  );
  provider.emit("said", { n: 1 });
  host.proxy.deliver({ service: "demo.echo/v1", event: "said", data: { n: 99 } });
  host.proxy.deliver({ service: "demo.echo/v1", event: "bell", data: { n: 10 } });
  assert.deepEqual(said, [1]);
  assert.deepEqual(bells, [10]);

  host.proxy.update([{ name: "demo.echo/v1", plugin: "custom-agents", methods: ["echo", "slow", "stream"], events: ["said", "bell"] }]);
  assert.deepEqual(
    host.calls.map((call) => [call.method, call.params.event]),
    [
      ["service.on", "bell"],
      ["service.on", "said"],
    ],
  );
  host.proxy.deliver({ service: "demo.echo/v1", event: "said", data: { n: 2 } });
  assert.deepEqual(said, [1, 2]);

  host.proxy.update([{ name: "demo.echo/v1", plugin: "agents", methods: ["echo", "slow", "stream"], events: ["said", "bell"] }]);
  await Promise.resolve();
  assert.deepEqual(
    host.calls.map((call) => [call.method, call.params.event]),
    [
      ["service.on", "bell"],
      ["service.on", "said"],
      ["service.off", "said"],
    ],
  );

  await offSaid();
  await offBell();
});

test("while the owner of a window provider is switched off, its local events still stay off the host", async () => {
  const host = fakeHost();
  const services = createWindowServices();
  services.provide(echoV1, echoImpl(), { owner: "agents", localEvents: ["said"] });
  services.attach(host.proxy);
  const entry = { name: "demo.echo/v1", plugin: "agents", methods: ["echo", "slow", "stream"], events: ["said", "bell"] };
  host.proxy.update([entry]);
  const off = services.get(echoV1).on("said", () => {});

  services.setDisabledOwners(["agents"]);
  host.proxy.update([]);
  services.setDisabledOwners([]);
  host.proxy.update([entry]);
  await Promise.resolve();

  assert.deepEqual(host.calls.filter((call) => call.method === "service.on"), []);
  await off();
});

test("has() checks both local window providers and the attached host, including after a third party replaces the local provider", async () => {
  const host = fakeHost((params) => ({ from: "third-party", method: params.method }));
  const services = createWindowServices();
  services.provide(echoV1, echoImpl(), { owner: "timer" });
  services.attach(host.proxy);

  assert.equal(services.has("demo.echo/v1"), true);
  assert.equal(services.has("demo.other/v1"), false);

  host.proxy.update([
    { name: "demo.echo/v1", plugin: "@ann/custom-echo", methods: ["echo", "slow", "stream"], events: ["said", "bell"] },
    { name: "demo.other/v1", plugin: "@ann/other", methods: ["ping"], events: [] },
  ]);
  assert.equal(services.has("demo.echo/v1"), true);
  assert.equal(services.has("demo.other/v1"), true);
  assert.deepEqual(await services.get(echoV1).echo({ text: "hi" }), { from: "third-party", method: "echo" });

  services.setDisabledOwners(["timer"]);
  assert.equal(services.has("demo.echo/v1"), true);

  host.proxy.update([]);
  assert.equal(services.has("demo.echo/v1"), false);
  assert.equal(services.has("demo.other/v1"), false);
});

test("a caller in the window can cancel, and the provider is told when nobody wants its answer any more", async () => {
  const services = createWindowServices();
  const signals = [];
  const waits = () => ({
    echo: (_params, caller) => {
      signals.push(caller.signal);
      return new Promise(() => {});
    },
    slow: (_params, caller) => {
      signals.push(caller.signal);
      return new Promise(() => {});
    },
    stream: (_params, caller) => {
      signals.push(caller.signal);
      return "done";
    },
  });
  const provider = services.provide(echoV1, waits(), { owner: "timer" });
  const echo = services.get(echoV1);

  const controller = new AbortController();
  const waiting = echo.echo({}, { signal: controller.signal });
  assert.equal(signals[0].aborted, false);
  controller.abort();
  await assert.rejects(waiting, { code: "canceled" });
  assert.equal(signals[0].aborted, true);

  await assert.rejects(echo.echo({}, { signal: controller.signal }), { code: "canceled" });
  assert.equal(signals.length, 1, "a call that was canceled before it started never reaches the provider");

  await assert.rejects(echo.slow({}), { code: "timeout" });
  assert.equal(signals[1].aborted, true, "running out of time tells the provider too");

  const late = new AbortController();
  assert.equal(await echo.stream({}, { signal: late.signal }), "done");
  late.abort();
  assert.equal(signals[2].aborted, false, "an answered call is not canceled afterwards");

  const orphan = echo.echo({});
  await provider.dispose();
  await assert.rejects(orphan, { code: "peer-gone" });
  assert.equal(signals[3].aborted, true);
});
