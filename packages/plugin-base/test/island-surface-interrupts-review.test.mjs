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
    showBanner: true,
    flashWings: true,
    requestPage: true,
    setStatus: true,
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

test("S1: flashWings enforces 30s cooldown, shared attention quota, DND/demotion rejection, and stops 400ms flashing", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/flasher" };
    await env.call("setPolicy", { plugins: { "@alice/flasher": { reveal: true } } }, { window: "island" });

    let acceptedCount = 0;
    let rejectedCooldown = 0;
    for (let i = 0; i < 25; i += 1) {
      const res = await env.call(
        "flashWings",
        { right: { text: i % 2 ? "ON" : "OFF", tone: i % 2 ? "danger" : "success" }, ttlMs: 2_000 },
        caller,
      );
      if (res.accepted) acceptedCount += 1;
      else if (res.reason === "rate-limited") {
        rejectedCooldown += 1;
        assert.ok(res.retryAfterMs > 0);
      }
      env.advance(400);
    }
    assert.equal(acceptedCount, 1);
    assert.equal(rejectedCooldown, 24);

    const retractedSnap = await env.call("snapshot", null, { window: "island" });
    assert.equal(retractedSnap.plugins.length, 0);

    await env.call("clear", { kinds: ["wings"] }, caller);
    env.surface.release("@alice/flasher");
    const bypass = await env.call("flashWings", { right: { text: "BYPASS" } }, caller);
    assert.equal(bypass.accepted, false);
    assert.equal(bypass.reason, "rate-limited");

    env.advance(25_000);
    const second = await env.call("flashWings", { right: { text: "OK-2" } }, caller);
    assert.equal(second.accepted, true);
    assert.equal(second.remainingQuota, 1);

    env.advance(30_000);
    const revealSharesPool = await env.call("requestReveal", { reason: "shared" }, caller);
    assert.equal(revealSharesPool.accepted, true);
    assert.equal(revealSharesPool.remainingQuota, 0);

    env.advance(30_000);
    const quotaOut = await env.call("flashWings", { right: { text: "NO-QUOTA" } }, caller);
    assert.equal(quotaOut.accepted, false);
    assert.equal(quotaOut.reason, "quota-exceeded");
    assert.ok(quotaOut.retryAfterMs > 0);

    env.advance(601_000);
    await env.call("setPolicy", { dnd: true }, { window: "island" });
    assert.deepEqual(await env.call("flashWings", { right: { text: "DND" } }, caller), {
      accepted: false,
      reason: "dnd",
    });

    await env.call(
      "setPolicy",
      {
        dnd: false,
        demotions: { "@alice/flasher": { reason: "consecutive-dismissals", at: env.now(), count: 3 } },
      },
      { window: "island" },
    );
    assert.deepEqual(await env.call("flashWings", { right: { text: "DEMOTED" } }, caller), {
      accepted: false,
      reason: "demoted",
    });
  } finally {
    await env.stop();
  }
});

test("M1 host: setStatus rate-limits state changes to 10s, gates blink by elevated permission+toggle, and arbitrates ties first-come", async () => {
  const declared = {
    "@alice/worker": { permissions: ["island:surface-status"] },
    "@bob/vip": { permissions: ["island:surface-status", "island:surface-elevated"] },
    "@carol/peer": { permissions: ["island:surface-status"] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const alice = { plugin: "@alice/worker" };
    const bob = { plugin: "@bob/vip" };
    const carol = { plugin: "@carol/peer" };
    await env.call(
      "setPolicy",
      {
        plugins: {
          "@alice/worker": { status: true },
          "@bob/vip": { status: true, elevated: false },
          "@carol/peer": { status: true },
        },
      },
      { window: "island" },
    );

    const a1 = await env.call("setStatus", { state: "running", label: "Step 1", blink: true, ttlMs: 30_000 }, alice);
    assert.equal(a1.accepted, true);
    assert.equal(a1.blink, false);

    env.advance(400);
    const aLabelOnly = await env.call("setStatus", { state: "running", label: "Step 2", ttlMs: 30_000 }, alice);
    assert.equal(aLabelOnly.accepted, true);

    env.advance(400);
    const aFlip = await env.call("setStatus", { state: "attention", label: "Flash!", ttlMs: 30_000 }, alice);
    assert.equal(aFlip.accepted, false);
    assert.equal(aFlip.reason, "rate-limited");
    assert.ok(aFlip.retryAfterMs > 0);

    env.advance(10_000);
    const aFlipAllowed = await env.call("setStatus", { state: "attention", label: "Now ok", ttlMs: 30_000 }, alice);
    assert.equal(aFlipAllowed.accepted, true);

    const bNoToggle = await env.call("setStatus", { state: "running", label: "No toggle", blink: true, ttlMs: 30_000 }, bob);
    assert.equal(bNoToggle.accepted, true);
    assert.equal(bNoToggle.blink, false);

    await env.call(
      "setPolicy",
      { plugins: { "@alice/worker": { status: true }, "@bob/vip": { status: true, elevated: true }, "@carol/peer": { status: true } } },
      { window: "island" },
    );
    env.advance(10_000);
    const bBlink = await env.call("setStatus", { state: "running", label: "Blinking", blink: true, ttlMs: 30_000 }, bob);
    assert.equal(bBlink.accepted, true);
    assert.equal(bBlink.blink, true);

    await env.call("clear", { kinds: ["status"] }, alice);
    env.advance(1_000);
    const cSameTier = await env.call("setStatus", { state: "running", label: "Later peer", priority: 50, ttlMs: 30_000 }, carol);
    assert.equal(cSameTier.accepted, true);
    assert.equal(cSameTier.active, false);
    assert.equal(cSameTier.winner, "@bob/vip");
  } finally {
    await env.stop();
  }
});

test("M3 host: showBanner and flashWings reject built-in system/notification icon tokens and categories", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/spoof" };
    for (const icon of ["volume", "lock", "battery", "bluetooth", "bell", "calendar", "music", "camera", "microphone"]) {
      await assert.rejects(() => env.call("showBanner", { title: "Fake", icon }, caller), { code: "forbidden" });
      await assert.rejects(() => env.call("flashWings", { left: { icon }, right: { text: "50%" } }, caller), { code: "forbidden" });
    }
    await assert.rejects(
      () => env.call("showBanner", { title: "Fake cat", category: "reminder" }, caller),
      { code: "forbidden" },
    );
    const okBanner = await env.call("showBanner", { title: "Deploy ready", icon: "rocket" }, caller);
    assert.equal(okBanner.accepted, true);
  } finally {
    await env.stop();
  }
});

test("M4 & M5 host: requestPage stages before plugin page sync, reconciles after sync, and shares the single ownedPagesOf lookup", async () => {
  const declared = {
    "@a/p": { permissions: [], slots: ["island.page/v1"] },
    "@b/new": { permissions: ["island:surface-urgent-page"], slots: ["island.page/v1"] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    assert.equal(typeof env.surface.ownedPagesOf, "function");
    assert.equal(env.surface.interruptOwnedPagesOf, undefined);

    await env.call(
      "setPolicy",
      {
        ownedPages: { "@a/p": ["a-page"] },
        plugins: { "@b/new": { urgentPage: true } },
      },
      { window: "island" },
    );

    await assert.rejects(() => env.call("requestPage", { page: "settings" }, { plugin: "@b/new" }), { code: "forbidden" });
    await assert.rejects(() => env.call("requestPage", { page: "a-page" }, { plugin: "@b/new" }), { code: "forbidden" });

    const staged = await env.call("requestPage", { page: "b-page", reason: "Ready" }, { plugin: "@b/new" });
    assert.equal(staged.accepted, true);
    assert.equal(staged.pending, true);

    await env.call(
      "setPolicy",
      {
        ownedPages: { "@a/p": ["a-page"], "@b/new": ["b-page"] },
        plugins: { "@b/new": { urgentPage: true } },
      },
      { window: "island" },
    );
    const reconciled = await env.call("snapshot", null, { window: "island" });
    const bEntry = reconciled.plugins.find((p) => p.plugin === "@b/new");
    assert.equal(bEntry?.pageRequest?.page, "b-page");
    assert.equal(bEntry?.pageRequest?.pending, undefined);

    await assert.rejects(() => env.call("requestPage", { page: "wrong-page" }, { plugin: "@b/new" }), { code: "forbidden" });

    env.surface.release("@b/new");
    const afterRestart = await env.call("requestPage", { page: "b-v2" }, { plugin: "@b/new" });
    assert.equal(afterRestart.accepted, true);
    assert.equal(afterRestart.pending, true);

    await env.call(
      "setPolicy",
      { ownedPages: { "@a/p": ["a-page"], "@b/new": ["b-other"] } },
      { window: "island" },
    );
    const revoked = await env.call("snapshot", null, { window: "island" });
    assert.equal(revoked.plugins.find((p) => p.plugin === "@b/new"), undefined);
  } finally {
    await env.stop();
  }
});

test("M6 host: turning off master surface switch also disables urgentPage and setStatus", async () => {
  const declared = {
    "@alice/all": { permissions: ["island:surface-urgent-page", "island:surface-status"], slots: ["island.page/v1"] },
  };
  const env = setupSurface({
    declaredOf: (plugin) => declared[plugin] ?? null,
    ownedPagesOf: () => ["alice-page"],
  });
  try {
    await env.call(
      "setPolicy",
      { plugins: { "@alice/all": { surface: false, urgentPage: true, status: true } } },
      { window: "island" },
    );
    const caller = { plugin: "@alice/all" };
    assert.deepEqual(await env.call("requestPage", { page: "alice-page", urgent: true }, caller), {
      accepted: false,
      reason: "disabled",
    });
    assert.deepEqual(await env.call("setStatus", { state: "running", label: "Work" }, caller), {
      accepted: false,
      reason: "disabled",
    });
  } finally {
    await env.stop();
  }
});

test("N1 host: alternating setStatus and clear cannot bypass the 10s status cooldown", async () => {
  const env = setupSurface({ declaredOf: () => ({ permissions: ["island:surface-status"] }) });
  try {
    const alice = { plugin: "@alice/worker" };
    await env.call("setPolicy", { plugins: { "@alice/worker": { status: true } } }, { window: "island" });
    const live = () => env.surface.entries.get("@alice/worker")?.status ?? null;
    const seen = [];
    for (let i = 0; i < 20; i++) {
      if (i % 2 === 0) await env.call("setStatus", { state: "attention", label: "x", ttlMs: 60_000 }, alice);
      else await env.call("clear", { kinds: ["status"] }, alice);
      env.surface.flushVisual();
      const value = live() ? 1 : 0;
      if (seen.at(-1) !== value) seen.push(value);
      env.advance(400);
    }
    assert.ok(seen.length <= 2, `visible changes: ${JSON.stringify(seen)}`);
    env.advance(10_000);
    env.surface.flushVisual();
    assert.equal(live(), null);
  } finally {
    await env.stop();
  }
});

test("N1 host: a clear inside the cooldown is cancelled by a later set and counts as a change once applied", async () => {
  const env = setupSurface({ declaredOf: () => ({ permissions: ["island:surface-status"] }) });
  try {
    const alice = { plugin: "@alice/worker" };
    await env.call("setPolicy", { plugins: { "@alice/worker": { status: true } } }, { window: "island" });
    const live = () => env.surface.entries.get("@alice/worker")?.status ?? null;
    await env.call("setStatus", { state: "attention", label: "x", ttlMs: 60_000 }, alice);
    env.advance(1_000);
    await env.call("clear", { kinds: ["status"] }, alice);
    assert.ok(live());
    env.advance(1_000);
    const again = await env.call("setStatus", { state: "attention", label: "y", ttlMs: 60_000 }, alice);
    assert.equal(again.accepted, true);
    env.advance(20_000);
    env.surface.flushVisual();
    assert.equal(live().label, "y");
    await env.call("clear", { kinds: ["status"] }, alice);
    assert.equal(live(), null);
    env.advance(1_000);
    const quick = await env.call("setStatus", { state: "attention", label: "z", ttlMs: 60_000 }, alice);
    assert.equal(quick.accepted, false);
    assert.equal(quick.reason, "rate-limited");
  } finally {
    await env.stop();
  }
});
