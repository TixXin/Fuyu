import assert from "node:assert/strict";
import { test } from "node:test";
import { Context } from "cordis";
import { IslandSurface } from "../src/app/islandSurface.mjs";
import {
  createAttentionState,
  recordAttentionDismiss,
  restoreAttentionState,
} from "../src/app/islandSurfaceArbitration.mjs";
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
    ctx,
    services,
    surface,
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

test("S1: setHold enforces DND, attention quota, cooldown across clear/restart, and continuous renewal ceiling", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/holder" };

    await env.call("setPolicy", { dnd: true }, { window: "island" });
    const dndHold = await env.call("setHold", { reason: "during-dnd", ttlMs: 60_000 }, caller);
    assert.deepEqual(dndHold, { accepted: false, reason: "dnd" });

    await env.call("setPolicy", { dnd: false }, { window: "island" });
    const startAt = env.now();
    const first = await env.call("setHold", { reason: "build", ttlMs: 60_000 }, caller);
    assert.equal(first.accepted, true);
    assert.equal(first.expiresAt, startAt + 60_000);
    assert.equal(first.remainingQuota, 2);

    env.advance(50_000);
    const renew1 = await env.call("setHold", { reason: "build", ttlMs: 120_000 }, caller);
    assert.equal(renew1.accepted, true);
    assert.equal(renew1.expiresAt, startAt + 170_000);

    env.advance(100_000);
    const renew2 = await env.call("setHold", { reason: "build", ttlMs: 200_000 }, caller);
    assert.equal(renew2.accepted, true);
    assert.equal(renew2.expiresAt, startAt + 300_000);

    env.advance(10_000);
    const renewAtCap = await env.call("setHold", { reason: "build", ttlMs: 60_000 }, caller);
    assert.equal(renewAtCap.accepted, false);
    assert.equal(renewAtCap.reason, "rate-limited");
    assert.ok(renewAtCap.retryAfterMs > 0);

    env.advance(140_001);
    const tooSoonAfterExpiry = await env.call("setHold", { reason: "again", ttlMs: 60_000 }, caller);
    assert.equal(tooSoonAfterExpiry.accepted, false);
    assert.equal(tooSoonAfterExpiry.reason, "rate-limited");

    env.advance(30_000);
    const stillCapped = await env.call("setHold", { reason: "ep2", ttlMs: 60_000 }, caller);
    assert.equal(stillCapped.accepted, false);
    assert.equal(stillCapped.reason, "rate-limited");

    env.advance(580_000);
    const second = await env.call("setHold", { reason: "ep2", ttlMs: 60_000 }, caller);
    assert.equal(second.accepted, true);
    assert.equal(second.remainingQuota, 2);

    await env.call("clear", { kinds: ["hold"] }, caller);
    const tooSoonAfterClear = await env.call("setHold", { reason: "bypass", ttlMs: 60_000 }, caller);
    assert.equal(tooSoonAfterClear.accepted, false);
    assert.equal(tooSoonAfterClear.reason, "rate-limited");

    env.advance(30_000);
    const third = await env.call("setHold", { reason: "ep3", ttlMs: 10_000 }, caller);
    assert.equal(third.accepted, true);
    assert.equal(third.remainingQuota, 1);

    env.advance(45_000);
    const fourth = await env.call("setHold", { reason: "ep4", ttlMs: 10_000 }, caller);
    assert.equal(fourth.accepted, true);
    assert.equal(fourth.remainingQuota, 0);

    env.advance(45_000);
    const fifth = await env.call("setHold", { reason: "ep5", ttlMs: 10_000 }, caller);
    assert.equal(fifth.accepted, false);
    assert.equal(fifth.reason, "quota-exceeded");
  } finally {
    await env.stop();
  }
});

test("S2 & L4: hoverCard rejects built-in categories, gates urgent by elevated permission + toggle, and enforces urgent TTL", async () => {
  const declared = {
    "@alice/plain": { permissions: [], commands: ["open"], network: [] },
    "@alice/vip": { permissions: ["island:surface-elevated"], commands: ["open"], network: [] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const plain = { plugin: "@alice/plain" };
    const vip = { plugin: "@alice/vip" };

    for (const cat of ["agent", "music", "meeting", "todo", "unread", "timer"]) {
      await assert.rejects(
        () => env.call("setHoverCard", { title: "Spoof", category: cat }, vip),
        { code: "forbidden" },
      );
    }

    await env.call("setHoverCard", { title: "Custom", category: "plugin:deploy" }, plain);
    const spoof = await env.call("setHoverCard", { title: "Urgent spoof", urgent: true }, plain);
    assert.equal(spoof.accepted, true);
    assert.equal(spoof.urgent, false);
    assert.equal(spoof.reason, "permission-undeclared");

    const beforeToggle = await env.call("setHoverCard", { title: "VIP alert", urgent: true }, vip);
    assert.equal(beforeToggle.accepted, true);
    const snapBefore = await env.call("snapshot", null, { window: "island" });
    const vipBefore = snapBefore.plugins.find((p) => p.plugin === "@alice/vip");
    assert.equal(vipBefore.hoverCard.urgent, false);

    await env.call("setPolicy", { plugins: { "@alice/vip": { elevated: true } } }, { window: "island" });
    const afterToggle = await env.call("setHoverCard", { title: "VIP alert", urgent: true }, vip);
    assert.equal(afterToggle.accepted, true);
    assert.equal(afterToggle.expiresAt, env.now() + 30_000);
    const snapAfter = await env.call("snapshot", null, { window: "island" });
    const vipAfter = snapAfter.plugins.find((p) => p.plugin === "@alice/vip");
    assert.equal(vipAfter.hoverCard.urgent, true);
    assert.equal(vipAfter.hoverCard.category, "plugin");
  } finally {
    await env.stop();
  }
});

test("M2 & L5: restorePlugin rejects stale setPolicy re-demotion and setPolicy hydration emits changed", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/noisy" };
    const events = [];
    const client = env.services.get(env.ctx, islandSurfaceV1);
    const off = client.on("changed", (snap) => events.push(snap));

    await env.call("setGlow", { tone: "warning" }, caller);
    const eventsBefore = events.length;

    const demotedAt = env.now();
    await env.call(
      "setPolicy",
      { demotions: { "@alice/noisy": { reason: "consecutive-dismissals", at: demotedAt, count: 3 } } },
      { window: "island" },
    );
    assert.ok(events.length > eventsBefore);
    assert.equal(events[events.length - 1].plugins.length, 0);
    assert.equal(events[events.length - 1].demotions["@alice/noisy"].count, 3);

    env.advance(1_000);
    await env.call("restorePlugin", { plugin: "@alice/noisy" }, { window: "settings" });

    await env.call(
      "setPolicy",
      { demotions: { "@alice/noisy": { reason: "consecutive-dismissals", at: demotedAt, count: 3 } } },
      { window: "island" },
    );
    const snapAfterStale = await env.call("snapshot", null, { window: "island" });
    assert.equal(snapAfterStale.demotions["@alice/noisy"], undefined);

    const glowAfterRestore = await env.call("setGlow", { tone: "info" }, caller);
    assert.equal(glowAfterRestore.accepted, true);
    await off();
  } finally {
    await env.stop();
  }
});

test("M4 & N6: DND blocks setGlow while preserving setLine drop/always on host for post-DND recovery", async () => {
  const declared = { "@alice/vip": { permissions: ["island:surface-elevated"] } };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const caller = { plugin: "@alice/vip" };
    await env.call("setPolicy", { dnd: true, plugins: { "@alice/vip": { elevated: true } } }, { window: "island" });

    const glow = await env.call("setGlow", { tone: "danger", lane: "elevated", pulse: true }, caller);
    assert.deepEqual(glow, { accepted: false, reason: "dnd" });

    await env.call("setLine", { text: "Meeting", lane: "elevated", drop: true, always: true }, caller);
    const snap = await env.call("snapshot", null, { window: "island" });
    assert.equal(snap.dnd, true);
    assert.equal(snap.plugins[0].line.drop, true);
    assert.equal(snap.plugins[0].line.always, true);
  } finally {
    await env.stop();
  }
});

test("L1, L2, L6, L10: percent-encoded traversal rejected, repeated dismiss idempotent, plugin snapshot scoped, restart preserves cooldown", async () => {
  const env = setupSurface();
  try {
    const a = { plugin: "@alice/a" };
    const b = { plugin: "@bob/b" };

    await assert.rejects(
      () => env.call("setHoverCard", { title: "Bad", cover: "fuyu-plugin://localhost/packages/@alice/a/..%2f..%2f@bob%2fb/x.png" }, a),
      { code: "bad-params" },
    );
    await assert.rejects(
      () => env.call("setHoverCard", { title: "Bad2", cover: "fuyu-plugin://localhost/packages/@alice/a/..%252f@bob/x.png" }, a),
      { code: "bad-params" },
    );

    let att = createAttentionState();
    for (let i = 0; i < 3; i += 1) att = recordAttentionDismiss(att, 10_000 + i).state;
    assert.equal(att.demoted.count, 3);
    const fourthDismiss = recordAttentionDismiss(att, 20_000);
    assert.equal(fourthDismiss.demotedNow, false);
    assert.equal(fourthDismiss.state.demoted.count, 3);
    assert.equal(fourthDismiss.state.demoted.at, 10_002);
    const restored = restoreAttentionState(fourthDismiss.state, 25_000);
    assert.equal(restored.demoted, null);
    assert.equal(restored.restoredAt, 25_000);

    await env.call("setLine", { text: "A line" }, a);
    await env.call("setLine", { text: "B line" }, b);
    await env.call("setPolicy", { dnd: true, plugins: { "@alice/a": { reveal: true } } }, { window: "island" });

    const snapA = await env.call("snapshot", null, a);
    assert.deepEqual(snapA.plugins.map((p) => p.plugin), ["@alice/a"]);
    assert.equal(snapA.dnd, false);
    assert.deepEqual(snapA.demotions, {});

    const snapWin = await env.call("snapshot", null, { window: "island" });
    assert.equal(snapWin.plugins.length, 2);
    assert.equal(snapWin.dnd, true);

    await env.call("setPolicy", { dnd: false, plugins: { "@alice/a": { reveal: true } } }, { window: "island" });
    const rev1 = await env.call("requestReveal", { reason: "r1" }, a);
    assert.equal(rev1.accepted, true);
    env.surface.release("@alice/a");
    const revAfterRestart = await env.call("requestReveal", { reason: "r2" }, a);
    assert.equal(revAfterRestart.accepted, false);
    assert.equal(revAfterRestart.reason, "rate-limited");
  } finally {
    await env.stop();
  }
});
