import assert from "node:assert/strict";
import { test } from "node:test";
import { Context } from "cordis";
import { IslandSurface } from "../src/app/islandSurface.mjs";
import { Services } from "../src/host/services.mjs";
import { defineService } from "../src/services.mjs";

const islandSurfaceV1 = defineService("island.surface/v1", {
  methods: {
    setLine: true,
    setGlow: true,
    setProgress: true,
    setHoverCard: true,
    setHold: true,
    requestReveal: true,
    clear: true,
    snapshot: true,
    setPolicy: true,
    reportFeedback: true,
    restorePlugin: true,
  },
  events: { changed: true },
});

function setupSurface(options = {}) {
  let time = 1_000_000;
  const ctx = new Context();
  const services = new Services();
  services.install(ctx);
  const surface = new IslandSurface({ services, now: () => time, debounceMs: 0, ...options });
  const stop = surface.install(ctx);
  const call = (method, params, caller) => services.invoke(islandSurfaceV1.name, method, params, caller);
  return {
    call,
    now: () => time,
    advance: (ms) => {
      time += ms;
      return time;
    },
    stop: async () => {
      stop();
      await ctx.fiber?.dispose?.();
    },
  };
}

const ISLAND = { window: "island" };

test("N1: a manual dismiss cancels the active reveal and the same reveal is only counted once", async () => {
  const declared = { "@alice/pinger": { permissions: [], commands: ["open"], network: [] } };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const caller = { plugin: "@alice/pinger" };
    await env.call("setPolicy", { allowReveal: true, defaultReveal: true }, ISLAND);
    const revealed = await env.call("requestReveal", { reason: "ping", holdMs: 4_000 }, caller);
    assert.equal(revealed.accepted, true);
    const before = await env.call("snapshot", null, ISLAND);
    assert.ok(before.plugins.find((p) => p.plugin === "@alice/pinger").reveal);

    for (let i = 0; i < 3; i += 1) {
      env.advance(500);
      await env.call("reportFeedback", { plugin: "@alice/pinger", kind: "dismiss" }, ISLAND);
    }
    const after = await env.call("snapshot", null, ISLAND);
    const entry = after.plugins.find((p) => p.plugin === "@alice/pinger");
    assert.ok(!entry || entry.reveal === null);
    assert.deepEqual(after.demotions, {});

    for (let i = 0; i < 2; i += 1) {
      env.advance(31_000);
      assert.equal((await env.call("requestReveal", { reason: `again-${i}`, holdMs: 4_000 }, caller)).accepted, true);
      const result = await env.call("reportFeedback", { plugin: "@alice/pinger", kind: "dismiss" }, ISLAND);
      assert.equal(result.demoted, i === 1);
    }
  } finally {
    await env.stop();
  }
});

test("N2: setHoverCard urgent without island:surface-elevated degrades silently instead of throwing", async () => {
  const declared = {
    "@alice/plain": { permissions: [], commands: ["open"], network: [] },
    "@alice/vip": { permissions: ["island:surface-elevated"], commands: ["open"], network: [] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    await env.call("setPolicy", { plugins: { "@alice/plain": { elevated: true }, "@alice/vip": { elevated: true } } }, ISLAND);
    const plain = await env.call("setHoverCard", { title: "Legacy urgent", urgent: true }, { plugin: "@alice/plain" });
    assert.equal(plain.accepted, true);
    assert.equal(plain.urgent, false);
    const snap = await env.call("snapshot", null, ISLAND);
    const plainCard = snap.plugins.find((p) => p.plugin === "@alice/plain").hoverCard;
    assert.equal(plainCard.title, "Legacy urgent");
    assert.equal(plainCard.urgent, false);

    const vip = await env.call("setHoverCard", { title: "Real urgent", urgent: true }, { plugin: "@alice/vip" });
    assert.equal(vip.accepted, true);
    assert.equal(vip.urgent, true);
  } finally {
    await env.stop();
  }
});

test("N3: after a hold reaches the 5-minute cap, the next hold waits for a real idle tuck or 10 minutes", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/holder" };
    const startAt = env.now();
    const first = await env.call("setHold", { reason: "build", ttlMs: 300_000 }, caller);
    assert.equal(first.accepted, true);
    assert.equal(first.expiresAt, startAt + 300_000);

    env.advance(300_000);
    env.advance(31_000);
    const tooSoon = await env.call("setHold", { reason: "again", ttlMs: 60_000 }, caller);
    assert.equal(tooSoon.accepted, false);
    assert.equal(tooSoon.reason, "rate-limited");
    assert.ok(tooSoon.retryAfterMs > 0);

    env.advance(120_000);
    await env.call("setPolicy", { idleTucked: true }, ISLAND);
    const afterTuck = await env.call("setHold", { reason: "again", ttlMs: 60_000 }, caller);
    assert.equal(afterTuck.accepted, true);
  } finally {
    await env.stop();
  }
});

test("N3: without an idle tuck the cooldown after the cap ends 10 minutes later", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/holder" };
    await env.call("setHold", { reason: "build", ttlMs: 300_000 }, caller);
    env.advance(300_000);
    env.advance(599_000);
    const early = await env.call("setHold", { reason: "again", ttlMs: 60_000 }, caller);
    assert.equal(early.accepted, false);
    assert.ok(early.retryAfterMs > 0 && early.retryAfterMs <= 1_000);
    env.advance(1_500);
    const later = await env.call("setHold", { reason: "again", ttlMs: 60_000 }, caller);
    assert.equal(later.accepted, true);
  } finally {
    await env.stop();
  }
});

test("N3: an idle tuck that happened before the cap does not release the cooldown", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/holder" };
    await env.call("setHold", { reason: "build", ttlMs: 300_000 }, caller);
    env.advance(100_000);
    await env.call("setPolicy", { idleTucked: true }, ISLAND);
    env.advance(200_000);
    env.advance(40_000);
    const blocked = await env.call("setHold", { reason: "again", ttlMs: 60_000 }, caller);
    assert.equal(blocked.accepted, false);
  } finally {
    await env.stop();
  }
});
