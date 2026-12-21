import assert from "node:assert/strict";
import { test } from "node:test";
import { Context } from "cordis";
import { IslandSurface } from "../src/app/islandSurface.mjs";
import { Services } from "../src/host/services.mjs";
import { INTERFACES, PEER_WINDOW, SLOTS } from "../src/protocol.mjs";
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
  const uses = [];
  const ctx = new Context();
  const services = new Services({
    onUse: (plugin, service, method) => uses.push({ plugin, service, method }),
  });
  services.install(ctx);
  const surface = new IslandSurface({ services, now: () => time, debounceMs: 0, ...options });
  const stop = surface.install(ctx);
  const call = (method, params, caller) => services.invoke(islandSurfaceV1.name, method, params, caller);
  return {
    ctx,
    services,
    surface,
    uses,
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

test("N6: setLine written during DND preserves drop and always for recovery after DND ends", async () => {
  const declared = { "@alice/vip": { permissions: ["island:surface-elevated"] } };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const caller = { plugin: "@alice/vip" };
    await env.call("setPolicy", { dnd: true, plugins: { "@alice/vip": { elevated: true } } }, { window: "island" });
    await env.call("setLine", { text: "Meeting soon", lane: "elevated", drop: true, always: true, ttlMs: 30_000 }, caller);

    const duringDnd = await env.call("snapshot", null, { window: "island" });
    assert.equal(duringDnd.dnd, true);
    assert.equal(duringDnd.plugins[0].line.drop, true);
    assert.equal(duringDnd.plugins[0].line.always, true);

    env.advance(5_000);
    await env.call("setPolicy", { dnd: false, plugins: { "@alice/vip": { elevated: true } } }, { window: "island" });
    const afterDnd = await env.call("snapshot", null, { window: "island" });
    assert.equal(afterDnd.dnd, false);
    assert.equal(afterDnd.plugins[0].line.drop, true);
    assert.equal(afterDnd.plugins[0].line.always, true);

    env.advance(25_000);
    const expired = await env.call("snapshot", null, { window: "island" });
    assert.equal(expired.plugins.length, 0);
  } finally {
    await env.stop();
  }
});

test("showBanner validates grow tiers, max 2 declared command actions, DND, quota, refund, dismiss demotion and access log", async () => {
  const declared = {
    "@alice/notify": { permissions: [], commands: ["reply", "open"] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const caller = { plugin: "@alice/notify" };

    await assert.rejects(() => env.call("showBanner", { title: "" }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("showBanner", { title: "Hi", grow: "huge" }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("showBanner", { title: "Hi", grow: { width: 200, height: 90 } }, caller), { code: "bad-params" });
    await assert.rejects(
      () =>
        env.call(
          "showBanner",
          {
            title: "Too many",
            actions: [
              { label: "A", command: "reply" },
              { label: "B", command: "open" },
              { label: "C", command: "reply" },
            ],
          },
          caller,
        ),
      { code: "bad-params" },
    );
    await assert.rejects(
      () => env.call("showBanner", { title: "Bad cmd", actions: [{ label: "Run", command: "undeclared" }] }, caller),
      { code: "bad-params" },
    );
    await assert.rejects(
      () => env.call("showBanner", { title: "Restricted" }, { plugin: "@alice/notify", window: PEER_WINDOW }),
      { code: "restricted" },
    );

    await env.call("setPolicy", { dnd: true }, { window: "island" });
    assert.deepEqual(await env.call("showBanner", { title: "Quiet" }, caller), { accepted: false, reason: "dnd" });

    await env.call("setPolicy", { dnd: false }, { window: "island" });
    const b1 = await env.call(
      "showBanner",
      {
        title: "Build succeeded",
        body: "v1.2.3 deployed",
        grow: "medium",
        ttlMs: 8_000,
        actions: [
          { label: "Open", command: "open", tone: "primary" },
          { label: "Reply", command: "reply" },
        ],
      },
      caller,
    );
    assert.equal(b1.accepted, true);
    assert.equal(b1.grow, "medium");
    assert.equal(b1.remainingQuota, 2);
    assert.equal(b1.expiresAt, env.now() + 8_000);
    assert.ok(env.uses.some((u) => u.plugin === "@alice/notify" && u.service === "island.surface/v1" && u.method === "showBanner"));

    await env.call("reportFeedback", { plugin: "@alice/notify", kind: "action" }, { window: "island" });
    const afterActionSnap = await env.call("snapshot", null, { window: "island" });
    assert.equal(afterActionSnap.plugins.length, 0);

    const b2 = await env.call("showBanner", { title: "Alert 1", grow: "compact" }, caller);
    assert.equal(b2.accepted, true);
    assert.equal(b2.remainingQuota, 2);

    const b3 = await env.call("showBanner", { title: "Alert 2", grow: "large" }, caller);
    assert.equal(b3.accepted, true);
    assert.equal(b3.remainingQuota, 1);

    const b4 = await env.call("showBanner", { title: "Alert 3" }, caller);
    assert.equal(b4.accepted, true);
    assert.equal(b4.remainingQuota, 0);

    const b5 = await env.call("showBanner", { title: "Alert 4" }, caller);
    assert.equal(b5.accepted, false);
    assert.equal(b5.reason, "quota-exceeded");
    assert.ok(b5.retryAfterMs > 0);

    env.advance(601_000);
    for (let i = 0; i < 3; i += 1) {
      env.advance(10);
      const shown = await env.call("showBanner", { title: `Dismiss ${i}` }, caller);
      assert.equal(shown.accepted, true);
      await env.call("reportFeedback", { plugin: "@alice/notify", kind: "dismiss", target: "banner" }, { window: "island" });
      await env.call("reportFeedback", { plugin: "@alice/notify", kind: "dismiss", target: "banner" }, { window: "island" });
    }
    const demotedRes = await env.call("showBanner", { title: "Blocked" }, caller);
    assert.deepEqual(demotedRes, { accepted: false, reason: "demoted" });
  } finally {
    await env.stop();
  }
});

test("flashWings enforces 2s hard cap, auto-retract, DND and release cleanup", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/audio" };
    await assert.rejects(() => env.call("flashWings", {}, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("flashWings", { left: {} }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("flashWings", { left: { icon: "sparkles" }, ttlMs: 0 }, caller), { code: "bad-params" });
    await assert.rejects(
      () => env.call("flashWings", { left: { icon: "sparkles" } }, { plugin: "@alice/audio", window: PEER_WINDOW }),
      { code: "restricted" },
    );

    await env.call("setPolicy", { dnd: true }, { window: "island" });
    assert.deepEqual(await env.call("flashWings", { left: { icon: "sparkles" }, right: { text: "80%" } }, caller), {
      accepted: false,
      reason: "dnd",
    });

    await env.call("setPolicy", { dnd: false }, { window: "island" });
    const start = env.now();
    const res = await env.call(
      "flashWings",
      { left: { icon: "sparkles", tone: "info" }, right: { text: "80%" }, label: "Level 80%", ttlMs: 9_000 },
      caller,
    );
    assert.equal(res.accepted, true);
    assert.equal(res.ttlMs, 2_000);
    assert.equal(res.expiresAt, start + 2_000);
    assert.equal(res.remainingQuota, 2);

    const liveSnap = await env.call("snapshot", null, { window: "island" });
    assert.equal(liveSnap.plugins[0].wings.right.text, "80%");

    env.advance(2_000);
    const retractedSnap = await env.call("snapshot", null, { window: "island" });
    assert.equal(retractedSnap.plugins.length, 0);

    env.advance(30_000);
    const second = await env.call("flashWings", { left: { text: "SYNC" } }, caller);
    assert.equal(second.accepted, true);
    env.surface.release("@alice/audio");
    const afterRelease = await env.call("snapshot", null, { window: "island" });
    assert.equal(afterRelease.plugins.length, 0);
  } finally {
    await env.stop();
  }
});

test("requestPage rejects foreign and built-in pages and gates urgent tier with permission + user toggle", async () => {
  const declared = {
    "@alice/panel": { permissions: [] },
    "@bob/urgent": { permissions: ["island:surface-urgent-page"] },
  };
  const ownedPages = {
    "@alice/panel": ["alice-page"],
    "@bob/urgent": ["bob-page"],
  };
  const env = setupSurface({
    declaredOf: (plugin) => declared[plugin] ?? null,
    ownedPagesOf: (plugin) => ownedPages[plugin] ?? [],
  });
  try {
    const alice = { plugin: "@alice/panel" };
    const bob = { plugin: "@bob/urgent" };

    await assert.rejects(() => env.call("requestPage", { page: "agents" }, alice), { code: "forbidden" });
    await assert.rejects(() => env.call("requestPage", { page: "bob-page" }, alice), { code: "forbidden" });
    await assert.rejects(() => env.call("requestPage", { page: "alice-page", urgent: true }, alice), { code: "permission-undeclared" });
    await assert.rejects(() => env.call("requestPage", { page: "alice-page" }, { plugin: "@alice/panel", window: PEER_WINDOW }), {
      code: "restricted",
    });

    const normal = await env.call("requestPage", { page: "alice-page", reason: "Check result" }, alice);
    assert.equal(normal.accepted, true);
    assert.equal(normal.page, "alice-page");
    assert.equal(normal.urgent, false);

    const urgentDisabled = await env.call("requestPage", { page: "bob-page", urgent: true }, bob);
    assert.deepEqual(urgentDisabled, { accepted: false, reason: "disabled" });

    await env.call("setPolicy", { plugins: { "@bob/urgent": { urgentPage: true } } }, { window: "island" });
    const urgentOk = await env.call("requestPage", { page: "bob-page", urgent: true, reason: "Needs approval" }, bob);
    assert.equal(urgentOk.accepted, true);
    assert.equal(urgentOk.urgent, true);
    assert.equal(urgentOk.remainingQuota, 2);

    await env.call("setPolicy", { dnd: true, plugins: { "@bob/urgent": { urgentPage: true } } }, { window: "island" });
    assert.deepEqual(await env.call("requestPage", { page: "bob-page", urgent: true }, bob), { accepted: false, reason: "dnd" });
  } finally {
    await env.stop();
  }
});

test("setStatus enforces permission + opt-in, arbitrates single slot across plugins, and releases on stop", async () => {
  const declared = {
    "@alice/plain": { permissions: [] },
    "@alice/runner": { permissions: ["island:surface-status"] },
    "@bob/alert": { permissions: ["island:surface-status"] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const plain = { plugin: "@alice/plain" };
    const alice = { plugin: "@alice/runner" };
    const bob = { plugin: "@bob/alert" };

    await assert.rejects(() => env.call("setStatus", { state: "running", label: "Working" }, plain), { code: "permission-undeclared" });
    await assert.rejects(() => env.call("setStatus", { state: "running", label: "Working" }, { plugin: "@alice/runner", window: PEER_WINDOW }), {
      code: "restricted",
    });
    assert.deepEqual(await env.call("setStatus", { state: "running", label: "Working" }, alice), { accepted: false, reason: "disabled" });

    await env.call(
      "setPolicy",
      { plugins: { "@alice/runner": { status: true }, "@bob/alert": { status: true } } },
      { window: "island" },
    );

    const a1 = await env.call("setStatus", { state: "running", label: "Building", ttlMs: 30_000 }, alice);
    assert.equal(a1.accepted, true);
    assert.equal(a1.active, true);
    assert.equal(a1.winner, "@alice/runner");

    env.advance(1_000);
    const b1 = await env.call("setStatus", { state: "attention", label: "Needs review", ttlMs: 30_000 }, bob);
    assert.equal(b1.accepted, true);
    assert.equal(b1.active, true);
    assert.equal(b1.winner, "@bob/alert");

    env.advance(1_000);
    const a2 = await env.call("setStatus", { state: "running", label: "Still building", ttlMs: 30_000 }, alice);
    assert.equal(a2.accepted, true);
    assert.equal(a2.active, false);
    assert.equal(a2.winner, "@bob/alert");

    env.surface.release("@bob/alert");
    const snapAfterStop = await env.call("snapshot", null, { window: "island" });
    assert.equal(snapAfterStop.plugins.length, 1);
    assert.equal(snapAfterStop.plugins[0].plugin, "@alice/runner");
    assert.equal(snapAfterStop.plugins[0].status.state, "running");

    env.advance(10_000);
    await env.call("clear", { kinds: ["status"] }, alice);
    const emptySnap = await env.call("snapshot", null, { window: "island" });
    assert.equal(emptySnap.plugins.length, 0);
  } finally {
    await env.stop();
  }
});

test("protocol and INTERFACES mark builtinOnly island slots as deprecated in favor of island.surface/v1", () => {
  for (const name of ["island.alert/v1", "island.notice/v1", "island.line/v1", "island.side/v1"]) {
    assert.equal(SLOTS[name].builtinOnly, true, name);
    assert.equal(SLOTS[name].deprecated?.use, "island.surface/v1", name);
    assert.equal(INTERFACES[name].deprecated?.use, "island.surface/v1", name);
  }
});
