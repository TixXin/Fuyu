import assert from "node:assert/strict";
import { test } from "node:test";
import { Context } from "cordis";
import { IslandSurface } from "../src/app/islandSurface.mjs";
import { Services } from "../src/host/services.mjs";

function setupSurface(options = {}) {
  let time = 3_000_000;
  const ctx = new Context();
  const services = new Services();
  services.install(ctx);
  const surface = new IslandSurface({ services, now: () => time, debounceMs: 0, ...options });
  const stop = surface.install(ctx);
  const events = [];
  const off = services
    .get(ctx, { name: "island.surface/v1", methods: {}, events: { changed: true } })
    .on("changed", (snap) => events.push(snap));
  const call = (method, params, caller) => services.invoke("island.surface/v1", method, params, caller);
  return {
    ctx,
    surface,
    events,
    call,
    now: () => time,
    advance: (ms) => {
      time += ms;
      return time;
    },
    stop: async () => {
      off();
      stop();
      await ctx.fiber?.dispose?.();
    },
  };
}

test("S1: setTint and tone changes are rate-limited to once per 30s and blocked by DND, demotion, and glow/motion switches", async () => {
  const declared = {
    "@alice/flash": { commands: ["ping"], slots: ["island.page/v1"], permissions: [] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const caller = { plugin: "@alice/flash" };

    const first = await env.call("setTint", { color: "#ff0000", strength: 0.4, ttlMs: 60_000 }, caller);
    assert.equal(first.accepted, true);
    assert.equal(first.color, "#ff0000");

    env.advance(1_000);
    const rapidChange = await env.call("setTint", { color: "#000000", strength: 0.4 }, caller);
    assert.equal(rapidChange.accepted, false);
    assert.equal(rapidChange.reason, "rate-limited");
    assert.equal(rapidChange.retryAfterMs, 29_000);

    const sameRenew = await env.call("setTint", { color: "#ff0000", strength: 0.4, ttlMs: 60_000 }, caller);
    assert.equal(sameRenew.accepted, true);

    await env.call("clear", { kinds: ["tint"] }, caller);
    env.advance(1_000);
    const afterClearFlash = await env.call("setTint", { color: "#ff0000", strength: 0.4 }, caller);
    assert.equal(afterClearFlash.accepted, false);
    assert.equal(afterClearFlash.reason, "rate-limited");

    env.advance(28_000);
    const afterCooldown = await env.call("setTint", { color: "#224488", strength: 0.3 }, caller);
    assert.equal(afterCooldown.accepted, true);
    assert.equal(afterCooldown.color, "#224488");

    const trailFirst = await env.call(
      "setTrail",
      { icon: "bell", label: "Ping", command: "ping", tone: "danger" },
      caller,
    );
    assert.equal(trailFirst.accepted, true);

    env.advance(1_000);
    const trailToneFlash = await env.call(
      "setTrail",
      { icon: "bell", label: "Ping", command: "ping", tone: "info" },
      caller,
    );
    assert.equal(trailToneFlash.accepted, false);
    assert.equal(trailToneFlash.reason, "rate-limited");

    const trailSameTone = await env.call(
      "setTrail",
      { icon: "bell", label: "Ping 2", command: "ping", tone: "danger" },
      caller,
    );
    assert.equal(trailSameTone.accepted, true);

    env.advance(30_000);
    await env.call("setPolicy", { dnd: true }, { window: "island" });
    const duringDnd = await env.call("setTint", { color: "#00ff00" }, caller);
    assert.deepEqual(duringDnd, { accepted: false, reason: "dnd" });

    await env.call("setPolicy", { dnd: false, plugins: { "@alice/flash": { glow: false } } }, { window: "island" });
    const glowOff = await env.call("setTint", { color: "#00ff00" }, caller);
    assert.deepEqual(glowOff, { accepted: false, reason: "disabled" });

    await env.call("setPolicy", { dnd: false, allowTint: false, plugins: { "@alice/flash": { glow: true } } }, { window: "island" });
    const motionOff = await env.call("setTint", { color: "#00ff00" }, caller);
    assert.deepEqual(motionOff, { accepted: false, reason: "disabled" });

    await env.call("setPolicy", { dnd: false, allowTint: true, plugins: { "@alice/flash": { glow: true } } }, { window: "island" });
    const restoredTint = await env.call("setTint", { color: "#113355" }, caller);
    assert.equal(restoredTint.accepted, true);

    await env.call(
      "setPolicy",
      {
        demotions: { "@alice/flash": { reason: "consecutive-dismissals", at: env.now(), count: 3 } },
      },
      { window: "island" },
    );
    const snapDemoted = await env.call("snapshot", null, { window: "island" });
    const flashEntry = snapDemoted.plugins.find((p) => p.plugin === "@alice/flash");
    assert.equal(flashEntry?.tint ?? null, null);

    env.advance(31_000);
    const duringDemoted = await env.call("setTint", { color: "#335577" }, caller);
    assert.deepEqual(duringDemoted, { accepted: false, reason: "demoted" });
  } finally {
    await env.stop();
  }
});

test("M1: interact feedback from persistent trail/sideRow buttons neither refunds reveal quota nor resets dismissal streak", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/noisy" };
    const island = { window: "island" };
    await env.call(
      "setPolicy",
      { allowReveal: true, defaultReveal: false, plugins: { "@alice/noisy": { reveal: true } } },
      island,
    );

    for (let i = 0; i < 3; i += 1) {
      const r = await env.call("requestReveal", { reason: `r-${i}` }, caller);
      assert.equal(r.accepted, true);
      if (i < 2) {
        const d = await env.call("reportFeedback", { plugin: "@alice/noisy", kind: "dismiss" }, island);
        assert.equal(d.demoted, false);
      }
      env.advance(31_000);
    }

    const exhausted = await env.call("requestReveal", { reason: "r-over" }, caller);
    assert.equal(exhausted.accepted, false);
    assert.equal(exhausted.reason, "quota-exceeded");

    for (let i = 0; i < 5; i += 1) {
      const interact = await env.call("reportFeedback", { plugin: "@alice/noisy", kind: "interact" }, island);
      assert.equal(interact.ok, true);
      assert.equal(interact.demoted, false);
    }

    const stillExhausted = await env.call("requestReveal", { reason: "still-over" }, caller);
    assert.equal(stillExhausted.accepted, false);
    assert.equal(stillExhausted.reason, "quota-exceeded");

    const thirdDismiss = await env.call("reportFeedback", { plugin: "@alice/noisy", kind: "dismiss" }, island);
    assert.equal(thirdDismiss.demoted, true);
    assert.equal(thirdDismiss.demotion.count, 3);

    await env.call("restorePlugin", { plugin: "@alice/noisy" }, { window: "settings" });
    env.advance(31_000);
    const revAgain = await env.call("requestReveal", { reason: "after-restore" }, caller);
    assert.equal(revAgain.accepted, true);
    await env.call("reportFeedback", { plugin: "@alice/noisy", kind: "dismiss" }, island);
    await env.call("reportFeedback", { plugin: "@alice/noisy", kind: "action" }, island);
    env.advance(31_000);
    const revAfterAction = await env.call("requestReveal", { reason: "after-action" }, caller);
    assert.equal(revAfterAction.accepted, true);
    assert.equal(revAfterAction.remainingQuota, 2);
  } finally {
    await env.stop();
  }
});

test("M2: setBadge stages pending badges before island syncs a plugin's pages and reconciles after sync or restart", async () => {
  const declared = {
    "@alice/notes": { commands: [], slots: ["island.page/v1"], permissions: [] },
    "@bob/new": { commands: [], slots: ["island.page/v1"], permissions: [] },
    "@carol/spoof": { commands: [], slots: ["island.page/v1"], permissions: [] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const island = { window: "island" };
    await env.call("setPolicy", { ownedPages: { "@alice/notes": ["alice-page"] } }, island);

    const bob = { plugin: "@bob/new" };
    await assert.rejects(() => env.call("setBadge", { page: "alice-page", text: "1" }, bob), { code: "forbidden" });
    await assert.rejects(() => env.call("setBadge", { page: "settings", text: "1" }, bob), { code: "forbidden" });

    const staged = await env.call("setBadge", { page: "bob-home", text: "3", label: "3 items" }, bob);
    assert.equal(staged.accepted, true);
    assert.equal(staged.pending, true);
    assert.equal(staged.page, "bob-home");

    const carol = { plugin: "@carol/spoof" };
    const carolStaged = await env.call("setBadge", { page: "not-carol-real-page", text: "9" }, carol);
    assert.equal(carolStaged.accepted, true);
    assert.equal(carolStaged.pending, true);

    await env.call(
      "setPolicy",
      {
        ownedPages: {
          "@alice/notes": ["alice-page"],
          "@bob/new": ["bob-home"],
          "@carol/spoof": ["carol-real-page"],
        },
      },
      island,
    );

    const snap = await env.call("snapshot", null, island);
    const bobEntry = snap.plugins.find((p) => p.plugin === "@bob/new");
    const carolEntry = snap.plugins.find((p) => p.plugin === "@carol/spoof");
    assert.equal(bobEntry?.badge?.page, "bob-home");
    assert.equal(bobEntry?.badge?.text, "3");
    assert.equal(carolEntry?.badge ?? null, null);

    env.surface.release("@bob/new");
    const afterRestart = await env.call("setBadge", { page: "bob-v2", text: "1" }, bob);
    assert.equal(afterRestart.accepted, true);
    assert.equal(afterRestart.pending, true);
  } finally {
    await env.stop();
  }
});

test("M3: trail and tint preserve first-claim order within the same lane so refreshing cannot evict an incumbent", async () => {
  const declared = {
    "@alice/first": { commands: ["a"], slots: [], permissions: [] },
    "@bob/second": { commands: ["b"], slots: [], permissions: [] },
    "@carol/vip": { commands: ["c"], slots: [], permissions: ["island:surface-elevated"] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const island = { window: "island" };
    await env.call("setPolicy", { plugins: { "@carol/vip": { elevated: true } } }, island);

    const firstTrail = await env.call("setTrail", { icon: "video", label: "Join A", command: "a", ttlMs: 10_000 }, { plugin: "@alice/first" });
    assert.equal(firstTrail.accepted, true);
    assert.equal(firstTrail.queued, undefined);

    env.advance(1_000);
    const secondTrail = await env.call("setTrail", { icon: "bell", label: "Bell B", command: "b", ttlMs: 10_000 }, { plugin: "@bob/second" });
    assert.equal(secondTrail.accepted, true);
    assert.equal(secondTrail.queued, true);

    env.advance(1_000);
    const refreshA = await env.call("setTrail", { icon: "video", label: "Join A updated", command: "a", ttlMs: 10_000 }, { plugin: "@alice/first" });
    assert.equal(refreshA.accepted, true);
    assert.equal(refreshA.queued, undefined);

    const snap = await env.call("snapshot", null, island);
    const entryA = snap.plugins.find((p) => p.plugin === "@alice/first");
    const entryB = snap.plugins.find((p) => p.plugin === "@bob/second");
    assert.ok(entryA.trail.claimedAt < entryB.trail.claimedAt);

    const firstTint = await env.call("setTint", { color: "#114488", ttlMs: 10_000 }, { plugin: "@alice/first" });
    assert.equal(firstTint.accepted, true);
    assert.equal(firstTint.queued, undefined);

    env.advance(1_000);
    const secondTint = await env.call("setTint", { color: "#884411", ttlMs: 10_000 }, { plugin: "@bob/second" });
    assert.equal(secondTint.accepted, true);
    assert.equal(secondTint.queued, true);

    const vipTint = await env.call("setTint", { color: "#226633", lane: "elevated", ttlMs: 10_000 }, { plugin: "@carol/vip" });
    assert.equal(vipTint.accepted, true);
    assert.equal(vipTint.queued, undefined);
  } finally {
    await env.stop();
  }
});
