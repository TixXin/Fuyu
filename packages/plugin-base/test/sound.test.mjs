import assert from "node:assert/strict";
import { test } from "node:test";
import { Context } from "cordis";
import { PluginSound, SOUND_EVENTS, SOUND_MIN_INTERVAL_MS, SOUND_SERVICE_NAME } from "../src/app/sound.mjs";
import { Services } from "../src/host/services.mjs";
import { SOURCE } from "../src/host/sources.mjs";
import { defineService } from "../src/services.mjs";

const soundDef = defineService(SOUND_SERVICE_NAME, {
  methods: {
    play: true,
    packs: true,
    events: true,
    setPolicy: true,
    reportPacks: true,
  },
  events: {
    changed: true,
    playRequested: true,
  },
});

function setupSound({ initialNow = 1000, entries = [] } = {}) {
  let clock = initialNow;
  const ctx = new Context();
  ctx.loader = { entries: () => entries };
  const services = new Services();
  services.install(ctx);
  const sound = new PluginSound({ services, now: () => clock, minIntervalMs: SOUND_MIN_INTERVAL_MS });
  const dispose = sound.install(ctx);
  const call = (method, params, caller) => services.invoke(SOUND_SERVICE_NAME, method, params, caller);
  const proxy = ctx.services.get(soundDef);
  return {
    ctx,
    services,
    sound,
    call,
    proxy,
    dispose,
    advance: (ms) => {
      clock += ms;
    },
  };
}

test("sound/v1 lists supported semantic events and combines builtin, local and plugin packs", async () => {
  const pluginEntry = {
    options: {
      id: "@acme/mech",
      disabled: false,
      [SOURCE]: {
        package: "@acme/mech",
        declared: {
          soundPacks: [
            {
              id: "tactile",
              name: { "zh-CN": "机械青轴", en: "Tactile" },
              dir: "sounds/tactile",
              events: { complete: "done.wav", notify: "click.ogg" },
            },
          ],
        },
      },
    },
  };
  const { call, proxy, dispose } = setupSound({ entries: [pluginEntry] });
  try {
    const events = await call("events", undefined, { plugin: "@someone/app" });
    assert.deepEqual(events, [...SOUND_EVENTS]);

    const changed = [];
    const off = proxy.on("changed", (payload) => changed.push(payload));

    const initial = await call("packs", undefined, { plugin: "@someone/app" });
    assert.equal(initial.length, 2);
    assert.equal(initial[0].id, "thumb-piano");
    assert.equal(initial[0].builtin, true);
    assert.equal(initial[1].id, "plugin:@acme/mech:tactile");
    assert.equal(initial[1].plugin, "@acme/mech");

    const updated = await call(
      "reportPacks",
      {
        packs: [{ id: "local-lofi", name: "Lo-Fi", plugin: null, builtin: false, events: ["complete", "notify"] }],
      },
      { window: "island" },
    );
    assert.equal(updated.length, 3);
    assert.ok(updated.some((pack) => pack.id === "local-lofi"));
    assert.equal(changed.length, 1);
    off();
  } finally {
    dispose();
  }
});

test("sound/v1 enforces per-plugin throttling, mute/quiet policy and rejects invalid events", async () => {
  const { call, proxy, advance, dispose } = setupSound({ initialNow: 5000 });
  try {
    const played = [];
    const off = proxy.on("playRequested", (req) => played.push(req));

    const first = await call("play", { event: "notify", volume: 0.8 }, { plugin: "@alice/demo" });
    assert.deepEqual(first, { played: true });
    assert.equal(played.length, 1);
    assert.equal(played[0].event, "notify");
    assert.equal(played[0].volume, 0.8);
    assert.equal(played[0].plugin, "@alice/demo");

    advance(100);
    const throttled = await call("play", { event: "complete" }, { plugin: "@alice/demo" });
    assert.deepEqual(throttled, { played: false, reason: "throttled" });
    assert.equal(played.length, 1);

    const otherPlugin = await call("play", { event: "complete" }, { plugin: "@bob/other" });
    assert.deepEqual(otherPlugin, { played: true });
    assert.equal(played.length, 2);

    advance(250);
    const afterWait = await call("play", { event: "warning" }, { plugin: "@alice/demo" });
    assert.deepEqual(afterWait, { played: true });
    assert.equal(played.length, 3);

    await assert.rejects(
      () => call("setPolicy", { muted: true }, { plugin: "@alice/demo" }),
      (error) => error.code === "forbidden",
    );

    await call("setPolicy", { muted: true, quietHours: false }, { window: "island" });
    advance(500);
    assert.deepEqual(
      await call("play", { event: "notify" }, { plugin: "@alice/demo" }),
      { played: false, reason: "muted" },
    );

    await call("setPolicy", { muted: false, quietHours: true }, { window: "island" });
    advance(500);
    assert.deepEqual(
      await call("play", { event: "notify" }, { plugin: "@alice/demo" }),
      { played: false, reason: "quiet-hours" },
    );

    await call("setPolicy", { muted: false, quietHours: false }, { window: "island" });
    await assert.rejects(
      () => call("play", { event: "not-a-real-event" }, { plugin: "@alice/demo" }),
      (error) => error.code === "bad-params",
    );
    await assert.rejects(
      () => call("play", { event: "notify", volume: 2 }, { plugin: "@alice/demo" }),
      (error) => error.code === "bad-params",
    );

    off();
  } finally {
    dispose();
  }
});

test("sound/v1 plays through the kernel sounds.play rpc and loads local packs without the island", async () => {
  const { call, sound, dispose } = setupSound({ initialNow: 8000 });
  const rpcCalls = [];
  const handlers = new Map();
  let localPacks = [{ id: "desk-pack", name: "木鱼", nameEn: "Woodblock", events: ["complete", "notify"] }];
  let nextPlay = { played: true };
  try {
    sound.attach({
      handle: (name, fn) => handlers.set(name, fn),
      call: async (method, params) => {
        rpcCalls.push({ method, params });
        if (method === "sounds.packs") return localPacks;
        if (method === "sounds.play") return nextPlay;
        throw new Error(`unexpected method ${method}`);
      },
    });
    await new Promise((resolve) => setTimeout(resolve, 10));
    const packs = await call("packs", undefined, { plugin: "@alice/demo" });
    assert.ok(packs.some((pack) => pack.id === "desk-pack" && pack.name?.en === "Woodblock"));

    const played = await call("play", { event: "complete", pack: "desk-pack", volume: 0.6 }, { plugin: "@alice/demo" });
    assert.deepEqual(played, { played: true });
    assert.deepEqual(rpcCalls.at(-1), {
      method: "sounds.play",
      params: { name: "complete", pack: "desk-pack", volume: 0.6 },
    });

    nextPlay = { played: false, reason: "quiet-hours" };
    const quiet = await call("play", { event: "notify" }, { plugin: "@bob/demo" });
    assert.deepEqual(quiet, { played: false, reason: "quiet-hours" });

    localPacks = [];
    handlers.get("sounds.packsChanged")?.();
    await new Promise((resolve) => setTimeout(resolve, 10));
    const afterRemove = await call("packs", undefined, { plugin: "@alice/demo" });
    assert.ok(!afterRemove.some((pack) => pack.id === "desk-pack"));
  } finally {
    dispose();
  }
});
