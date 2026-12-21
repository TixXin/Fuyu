import assert from "node:assert/strict";
import { test } from "node:test";
import { clipboardWriteAccess } from "../../../src/desktop/ui/features/clipboard/host/writeGate.mjs";
import { controlNoticeText, createControlNotices, declaredSurfaces, NOTICE_WINDOW_MS, provideMobileGrantsService } from "../../../src/desktop/ui/features/plugin-kernel/host/mobileGrantsHost.mjs";
import { actorOf } from "../../../src/desktop/ui/features/timer/host/index.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const GATEWAY = { plugin: "@fuyu/mobile-bridge" };

function entry(id, { source = "market", tier = "main", mobile = [], displayName = null, trusted = false, verified = false, official = false, unreviewed = false } = {}) {
  return {
    options: {
      id,
      ...(trusted ? { trusted: true } : {}),
      ...(verified ? { verified: true } : {}),
      ...(unreviewed ? { unreviewed: true } : {}),
      [TIER]: tier,
      [SOURCE]: { source, ...(official ? { official: true } : {}), displayName, declared: { permissions: [], mobile } },
    },
  };
}

function fakeHost(entries, rust = {}) {
  const calls = [];
  const notices = [];
  const emitted = [];
  const listeners = new Map();
  let impl = null;
  const ctx = {
    loader: { entries: () => entries },
    locale: { current: "en" },
    logger: () => ({ warn: () => undefined }),
    effect: (fn) => fn(),
    rust: {
      call: async (method, params) => {
        calls.push({ method, params });
        const name = method.replace("mobileSurface.", "");
        if (rust[name]) return rust[name](params);
        return {};
      },
      on: (event, fn) => listeners.set(event, fn),
    },
    services: {
      provide: (_definition, provided) => {
        impl = provided;
        return { emit: (event, data) => emitted.push({ event, data }) };
      },
      get: () => ({ notify: async (notice) => notices.push(notice) }),
    },
  };
  provideMobileGrantsService(ctx);
  return { impl, calls, notices, emitted, rustEvent: (name, payload) => listeners.get(name)?.(payload) };
}

const site = { plugin: "builtin:clipboard", device: "Pixel 9", level: "control", method: "pasteText" };

test("only the gateway's host part may authorize, record or revoke; app windows may only read", async () => {
  const host = fakeHost([entry("@fuyu/mobile-bridge", { official: true }), entry("@evil/clone"), entry("@fuyu/mobile-bridge-dev", { source: "manual" })], {
    grants: () => ({ grants: [] }),
  });
  for (const caller of [{ plugin: "@evil/clone" }, { plugin: "@fuyu/mobile-bridge", window: "settings" }, { window: "settings" }]) {
    await assert.rejects(host.impl.authorize(site, caller), { code: "forbidden" });
    await assert.rejects(host.impl.revoke({ plugin: "builtin:clipboard", level: "read" }, caller), { code: "forbidden" });
  }
  assert.deepEqual(await host.impl.grants(undefined, { window: "settings" }), { grants: [] });
  await assert.rejects(host.impl.grants(undefined, { plugin: "@evil/clone" }), { code: "forbidden" });
  assert.equal(host.calls.filter((call) => call.method === "authorize").length, 0);

  const restricted = fakeHost([entry("@fuyu/mobile-bridge", { tier: "restricted" })]);
  await assert.rejects(restricted.impl.authorize(site, GATEWAY), { code: "forbidden" });
  const manual = fakeHost([entry("@fuyu/mobile-bridge", { source: "manual" })]);
  await assert.rejects(manual.impl.authorize(site, GATEWAY), { code: "forbidden" });
});

test("authorize checks the call in Rust and passes its refusal on; only a control call recorded as succeeded shows on the island", async () => {
  let refuse = null;
  const host = fakeHost([entry("@fuyu/mobile-bridge", { official: true }), entry("@ann/home", { displayName: { "zh-CN": "家居", en: "Home" } })], {
    authorize: () => {
      if (refuse) throw Object.assign(new Error("no"), { code: refuse });
      return { allowed: true };
    },
  });
  assert.deepEqual(await host.impl.authorize(site, GATEWAY), { allowed: true });
  assert.deepEqual(host.calls.at(-1), { method: "mobileSurface.authorize", params: { pluginId: "builtin:clipboard", device: "Pixel 9", level: "control", method: "pasteText" } });
  assert.equal(host.notices.length, 0, "an allowed call has not run yet");
  const volume = { plugin: "builtin:system", device: "Pixel 9", level: "control", method: "setVolume" };
  await host.impl.record({ ...volume, outcome: "failed" }, GATEWAY);
  await host.impl.record({ ...volume, outcome: "denied" }, GATEWAY);
  assert.equal(host.notices.length, 0, "a refused or failed call is audited but not announced");
  assert.equal(host.calls.filter((call) => call.method === "mobileSurface.record").length, 2);
  await host.impl.record({ ...volume, outcome: "succeeded" }, GATEWAY);
  assert.equal(host.notices.length, 1);
  assert.equal(host.notices[0].title, "A phone is controlling this computer");
  assert.equal(host.notices[0].body, "Pixel 9 used Sound and screen: volume");
  await host.impl.record({ plugin: "@ann/home", device: "iPhone", level: "control", method: "lightsOff", outcome: "succeeded" }, GATEWAY);
  assert.equal(host.notices[1].body, "iPhone used Home: lightsOff", "a third-party method shows as the plugin named it, under the plugin's name");
  await host.impl.record({ ...site, level: "write", method: "copyText", outcome: "succeeded" }, GATEWAY);
  assert.equal(host.notices.length, 2, "write calls are not announced");
  assert.deepEqual(controlNoticeText({}, { kind: "once", device: "Pixel 9", owner: "builtin:clipboard", method: "pasteText" }, "zh-CN").body, "Pixel 9 用「剪贴板」粘到光标处");
  assert.deepEqual(controlNoticeText({}, { kind: "more", device: "Pixel 9", owner: "builtin:system", count: 3 }, "zh-CN").body, "Pixel 9 1 分钟内又用「声音与屏幕」操作了 3 次");

  refuse = "rate-limited";
  await assert.rejects(host.impl.authorize(site, GATEWAY), { code: "rate-limited" });
  refuse = "permission-denied";
  await assert.rejects(host.impl.authorize(site, GATEWAY), { code: "permission-denied" });
  refuse = "boom";
  await assert.rejects(host.impl.authorize(site, GATEWAY), { code: "failed" });
  assert.equal(host.notices.length, 2);

  await assert.rejects(host.impl.authorize({ ...site, level: "admin" }, GATEWAY), { code: "bad-params" });
  await assert.rejects(host.impl.authorize({ ...site, bucket: "fast" }, GATEWAY), { code: "bad-params" });
  await assert.rejects(host.impl.record({ ...site, outcome: "maybe" }, GATEWAY), { code: "bad-params" });
  await host.impl.record({ ...site, outcome: "rateLimited" }, GATEWAY);
  assert.deepEqual(host.calls.at(-1).params.outcome, "rateLimited");

  host.rustEvent("mobileSurface.changed", { grants: [{ pluginId: "builtin:clipboard", read: false }] });
  assert.deepEqual(host.emitted, [{ event: "changed", data: { grants: [{ pluginId: "builtin:clipboard", read: false }] } }]);
});

test("control notices: the first shows at once, the rest of the minute merge into one per phone and plugin", () => {
  let clock = 0;
  const timers = [];
  const shown = [];
  const notices = createControlNotices({
    notify: (notice) => shown.push(notice),
    now: () => clock,
    schedule: (fn) => timers.push(fn) - 1,
    cancel: () => undefined,
  });
  assert.equal(notices.note("Pixel", "builtin:clipboard", "pasteText"), "shown");
  clock = 10_000;
  assert.equal(notices.note("Pixel", "builtin:clipboard", "pasteText"), "merged");
  assert.equal(notices.note("Pixel", "builtin:clipboard", "pasteText"), "merged");
  assert.equal(notices.note("iPhone", "builtin:clipboard", "pasteText"), "shown");
  assert.equal(shown.length, 2);
  timers[0]();
  assert.deepEqual(shown.at(-1), { kind: "more", device: "Pixel", owner: "builtin:clipboard", count: 2 });
  timers[1]();
  assert.equal(shown.length, 3);
  clock = 10_000 + NOTICE_WINDOW_MS;
  assert.equal(notices.note("Pixel", "builtin:clipboard", "pasteText"), "shown");
});

test("declared surfaces exclude restricted and untrusted manual plugins but allow trusted or verified manual plugins", () => {
  const quotes = [{ id: "quotes", level: "read", methods: ["list"], events: ["changed"] }];
  const plugins = declaredSurfaces({
    loader: {
      entries: () => [
        entry("@alice/stocks", { mobile: quotes, displayName: { "zh-CN": "股票", en: "Stocks" } }),
        entry("@bob/hand", { source: "manual", mobile: quotes }),
        entry("@dave/trusted-hand", { source: "manual", trusted: true, mobile: quotes }),
        entry("@eve/verified-hand", { source: "manual", verified: true, mobile: quotes }),
        entry("@frank/team-restricted", { source: "market", tier: "restricted", mobile: quotes }),
        entry("@carol/plain"),
      ],
    },
  });
  assert.deepEqual(plugins, [
    { plugin: "@alice/stocks", displayName: { "zh-CN": "股票", en: "Stocks" }, surfaces: quotes },
    { plugin: "@dave/trusted-hand", displayName: null, surfaces: quotes },
    { plugin: "@eve/verified-hand", displayName: null, surfaces: quotes },
  ]);
});

test("mobileGrants, timer and clipboard gates require a verified official mobile-bridge package", async () => {
  const lookalikes = [
    entry("@fuyu/mobile-bridge", { source: "market", official: false }),
    entry("@fuyu/mobile-bridge", { source: "market", official: true, unreviewed: true }),
    entry("@fuyu/mobile-bridge", { source: "dev", official: true }),
    entry("@fuyu/mobile-bridge", { source: "manual", official: true }),
    entry("@fuyu/mobile-bridge", { source: "market", official: true, tier: "restricted" }),
  ];
  for (const fake of lookalikes) {
    const label = `${fake.options[SOURCE].source} official=${fake.options[SOURCE].official === true} unreviewed=${fake.options.unreviewed === true} tier=${fake.options[TIER]}`;
    const host = fakeHost([fake]);
    await assert.rejects(host.impl.authorize(site, GATEWAY), { code: "forbidden" }, label);
    const ctx = { loader: { entries: () => [fake] }, rust: { call: async () => ({ computer: true }) } };
    assert.equal(actorOf(ctx, GATEWAY), "@fuyu/mobile-bridge", label);
    assert.equal(await clipboardWriteAccess(ctx, GATEWAY), "forbidden", label);
  }

  for (const trustedEntry of [
    entry("@fuyu/mobile-bridge", { source: "market", official: true }),
    entry("@fuyu/mobile-bridge", { source: "builtin" }),
  ]) {
    const host = fakeHost([trustedEntry]);
    assert.deepEqual(await host.impl.authorize(site, GATEWAY), { allowed: true });
    const ctx = { loader: { entries: () => [trustedEntry] }, rust: { call: async () => null } };
    assert.equal(actorOf(ctx, GATEWAY), undefined);
    assert.equal(await clipboardWriteAccess(ctx, GATEWAY), "allowed");
  }
});
