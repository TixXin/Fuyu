import assert from "node:assert/strict";
import { test } from "node:test";
import { Context } from "cordis";
import { IslandSurface } from "../src/app/islandSurface.mjs";
import { Services } from "../src/host/services.mjs";
import { PEER_WINDOW } from "../src/protocol.mjs";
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

test("four-lane gating rejects privacy lane and requires permission plus user toggle for elevated and force reveal", async () => {
  const declared = {
    "@alice/normal": { permissions: [], commands: ["go"], network: [] },
    "@alice/elevated": {
      permissions: ["island:surface-elevated", "island:surface-force-reveal"],
      commands: ["go"],
      network: ["cdn.example.com"],
    },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const normal = { plugin: "@alice/normal" };
    const elevated = { plugin: "@alice/elevated" };

    await assert.rejects(() => env.call("setLine", { text: "Cam", lane: "privacy" }, elevated), { code: "forbidden" });
    await assert.rejects(() => env.call("setGlow", { tone: "danger", lane: "privacy" }, elevated), { code: "forbidden" });

    await assert.rejects(() => env.call("setLine", { text: "VIP", lane: "elevated" }, normal), { code: "permission-undeclared" });
    await assert.rejects(() => env.call("setLine", { text: "Drop", drop: true }, normal), { code: "permission-undeclared" });
    await assert.rejects(() => env.call("setLine", { text: "Always", always: true }, normal), { code: "permission-undeclared" });
    await assert.rejects(() => env.call("setGlow", { tone: "warning", lane: "elevated" }, normal), { code: "permission-undeclared" });
    await assert.rejects(() => env.call("requestReveal", { force: true }, normal), { code: "permission-undeclared" });

    const beforeToggle = await env.call("setLine", { text: "Meeting soon", lane: "elevated", drop: true, always: true }, elevated);
    assert.equal(beforeToggle.lane, "active");
    assert.equal(beforeToggle.priority, 48);

    const glowBeforeToggle = await env.call("setGlow", { tone: "warning", lane: "elevated", pulse: true }, elevated);
    assert.equal(glowBeforeToggle.lane, "active");
    assert.equal(glowBeforeToggle.priority, 42);

    const forceDenied = await env.call("requestReveal", { force: true, reason: "urgent" }, elevated);
    assert.deepEqual(forceDenied, { accepted: false, reason: "disabled" });

    await env.call(
      "setPolicy",
      {
        allowReveal: true,
        defaultReveal: false,
        plugins: { "@alice/elevated": { elevated: true, reveal: true, forceReveal: true } },
      },
      { window: "island" },
    );

    const afterToggle = await env.call("setLine", { text: "Meeting soon", lane: "elevated", priority: 72, drop: true, always: true }, elevated);
    assert.equal(afterToggle.lane, "elevated");
    assert.equal(afterToggle.priority, 72);

    const glowAfterToggle = await env.call("setGlow", { tone: "warning", lane: "elevated", pulse: true }, elevated);
    assert.equal(glowAfterToggle.lane, "elevated");
    assert.equal(glowAfterToggle.priority, 68);
    assert.ok(glowAfterToggle.priority < 80);

    const forceAllowed = await env.call("requestReveal", { force: true, reason: "urgent" }, elevated);
    assert.equal(forceAllowed.accepted, true);
    const snap = await env.call("snapshot", null, { window: "island" });
    assert.equal(snap.plugins[0].line.drop, true);
    assert.equal(snap.plugins[0].line.always, true);
    assert.equal(snap.plugins[0].reveal.force, true);
  } finally {
    await env.stop();
  }
});

test("mandatory TTL applies to non-background lanes while background allows persistent lines", async () => {
  const env = setupSurface();
  try {
    const bgCaller = { plugin: "@alice/bg" };
    const activeCaller = { plugin: "@alice/work" };

    const bgLine = await env.call("setLine", { text: "Ambient status", level: "ambient" }, bgCaller);
    assert.equal(bgLine.lane, "background");
    assert.equal(bgLine.expiresAt, null);

    const activeLine = await env.call("setLine", { text: "Compiling", level: "active" }, activeCaller);
    assert.equal(activeLine.lane, "active");
    assert.equal(activeLine.expiresAt, env.now() + 60_000);

    const glow = await env.call("setGlow", { tone: "info" }, activeCaller);
    assert.equal(glow.expiresAt, env.now() + 15_000);

    const hold = await env.call("setHold", { reason: "recording" }, activeCaller);
    assert.equal(hold.accepted, true);
    assert.equal(hold.expiresAt, env.now() + 60_000);

    const progress = await env.call("setProgress", { value: 0.4 }, activeCaller);
    assert.equal(progress.expiresAt, env.now() + 120_000);

    env.advance(60_001);
    const snap = await env.call("snapshot", null, { window: "island" });
    const bgEntry = snap.plugins.find((item) => item.plugin === "@alice/bg");
    const workEntry = snap.plugins.find((item) => item.plugin === "@alice/work");
    assert.equal(bgEntry.line.text, "Ambient status");
    assert.equal(workEntry.line, null);
    assert.equal(workEntry.glow, null);
    assert.equal(workEntry.hold, null);
    assert.equal(workEntry.progress.value, 0.4);
  } finally {
    await env.stop();
  }
});

test("attention quota, button refund, 3 consecutive dismissals auto-demote, DND block, and manual restore", async () => {
  const declared = {
    "@alice/alerts": { permissions: ["island:surface-elevated", "island:surface-force-reveal"], commands: ["open"] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const caller = { plugin: "@alice/alerts" };
    await env.call(
      "setPolicy",
      { allowReveal: true, defaultReveal: false, dnd: false, plugins: { "@alice/alerts": { reveal: true, forceReveal: true, elevated: true } } },
      { window: "island" },
    );

    for (let i = 0; i < 3; i += 1) {
      const res = await env.call("requestReveal", { reason: `ping-${i}` }, caller);
      assert.equal(res.accepted, true);
      env.advance(31_000);
    }

    const fourth = await env.call("requestReveal", { reason: "ping-3" }, caller);
    assert.equal(fourth.accepted, false);
    assert.equal(fourth.reason, "quota-exceeded");
    assert.ok(fourth.retryAfterMs > 0);

    await assert.rejects(() => env.call("reportFeedback", { plugin: "@alice/alerts", kind: "action" }, caller), { code: "forbidden" });
    await assert.rejects(() => env.call("restorePlugin", { plugin: "@alice/alerts" }, caller), { code: "forbidden" });
    await assert.rejects(() => env.call("reportFeedback", { plugin: "@alice/alerts", kind: "action" }, { window: PEER_WINDOW }), { code: "restricted" });

    await env.call("reportFeedback", { plugin: "@alice/alerts", kind: "action" }, { window: "island" });
    const afterRefund = await env.call("requestReveal", { reason: "ping-refunded" }, caller);
    assert.equal(afterRefund.accepted, true);
    env.advance(31_000);

    await env.call("setPolicy", { dnd: true }, { window: "island" });
    const blockedDnd = await env.call("requestReveal", { force: true, reason: "during-dnd" }, caller);
    assert.deepEqual(blockedDnd, { accepted: false, reason: "dnd" });

    await env.call("setPolicy", { dnd: false }, { window: "island" });
    await env.call("reportFeedback", { plugin: "@alice/alerts", kind: "action" }, { window: "island" });
    let thirdDismiss = null;
    env.advance(600_000);
    for (let i = 0; i < 3; i += 1) {
      env.advance(31_000);
      if (i === 2) {
        await env.call("setLine", { text: "Elevated alert", lane: "elevated", drop: true }, caller);
        await env.call("setGlow", { tone: "warning", lane: "elevated" }, caller);
        const activeHold = await env.call("setHold", { reason: "busy" }, caller);
        assert.equal(activeHold.accepted, true);
      }
      thirdDismiss = await env.call("reportFeedback", { plugin: "@alice/alerts", kind: "dismiss" }, { window: "island" });
      if (i < 2) {
        const again = await env.call("requestReveal", { reason: `dismiss-${i}` }, caller);
        assert.equal(again.accepted, true);
      }
    }
    assert.equal(thirdDismiss.demoted, true);
    assert.equal(thirdDismiss.demotion.reason, "consecutive-dismissals");
    assert.equal(thirdDismiss.demotion.count, 3);

    const demotedSnap = await env.call("snapshot", null, { window: "island" });
    assert.equal(demotedSnap.demotions["@alice/alerts"].count, 3);
    assert.equal(demotedSnap.plugins[0].line.lane, "background");
    assert.ok(demotedSnap.plugins[0].line.priority <= 29);
    assert.equal(demotedSnap.plugins[0].line.drop, undefined);
    assert.equal(demotedSnap.plugins[0].glow, null);
    assert.equal(demotedSnap.plugins[0].hold, null);

    await env.call("clear", {}, caller);
    const demotedReveal = await env.call("requestReveal", { force: true }, caller);
    assert.deepEqual(demotedReveal, { accepted: false, reason: "demoted" });
    const demotedGlow = await env.call("setGlow", { tone: "accent" }, caller);
    assert.deepEqual(demotedGlow, { accepted: false, reason: "demoted" });
    const demotedHold = await env.call("setHold", { reason: "try" }, caller);
    assert.deepEqual(demotedHold, { accepted: false, reason: "demoted" });

    const restored = await env.call("restorePlugin", { plugin: "@alice/alerts" }, { window: "settings" });
    assert.deepEqual(restored, { ok: true, restored: true });
    const afterRestoreLine = await env.call("setLine", { text: "Back online", lane: "elevated" }, caller);
    assert.equal(afterRestoreLine.lane, "elevated");
    assert.equal(afterRestoreLine.priority, 60);
  } finally {
    await env.stop();
  }
});

test("line.segments, hoverCard.cover authorization, category, and independent hold switch", async () => {
  const declared = {
    "@alice/media": { permissions: [], commands: ["play"], network: ["cdn.music.example", "*.art.example"] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const caller = { plugin: "@alice/media" };

    const segLine = await env.call(
      "setLine",
      {
        segments: [
          { kind: "icon", icon: "music", tone: "accent" },
          { kind: "text", text: "Track 1" },
          { kind: "progress", value: 0.5, label: "Play" },
          { kind: "countdown", targetAt: env.now() + 90_000, label: "Left" },
        ],
        command: "play",
      },
      caller,
    );
    assert.equal(segLine.accepted, true);
    assert.ok(segLine.text.includes("Track 1"));

    await assert.rejects(() => env.call("setLine", { segments: [] }, caller), { code: "bad-params" });
    await assert.rejects(
      () => env.call("setLine", { segments: [{ kind: "progress", value: 2 }] }, caller),
      { code: "bad-params" },
    );

    await env.call(
      "setHoverCard",
      {
        title: "Album",
        category: "plugin:music",
        cover: "https://cdn.music.example/cover.jpg",
        action: { label: "Play", command: "play", icon: "play" },
      },
      caller,
    );
    await env.call(
      "setHoverCard",
      {
        title: "Subdomain",
        category: "plugin:music",
        cover: "https://eu.art.example/cover.png",
      },
      caller,
    );
    await env.call(
      "setHoverCard",
      {
        title: "Inline",
        cover: "data:image/png;base64,iVBORw0KGgo=",
      },
      caller,
    );
    await env.call(
      "setHoverCard",
      {
        title: "Own Asset",
        cover: "fuyu-plugin://localhost/packages/@alice/media/assets/cover.png",
      },
      caller,
    );

    await assert.rejects(
      () => env.call("setHoverCard", { title: "Bad Host", cover: "https://evil.example/a.png" }, caller),
      { code: "bad-params" },
    );
    await assert.rejects(
      () => env.call("setHoverCard", { title: "Bad SVG", cover: "data:image/svg+xml;base64,PHN2Zz4=" }, caller),
      { code: "bad-params" },
    );
    await assert.rejects(
      () => env.call("setHoverCard", { title: "Cross Plugin", cover: "fuyu-plugin://localhost/packages/@bob/other/secret.png" }, caller),
      { code: "bad-params" },
    );
    await assert.rejects(
      () => env.call("setHoverCard", { title: "Traversal", cover: "fuyu-plugin://localhost/packages/@alice/media/../@bob/secret.png" }, caller),
      { code: "bad-params" },
    );
    await assert.rejects(
      () => env.call("setHoverCard", { title: "Bad Category", category: "system" }, caller),
      { code: "bad-params" },
    );

    await env.call("setPolicy", { plugins: { "@alice/media": { hold: false } } }, { window: "island" });
    const holdDisabled = await env.call("setHold", { reason: "playing" }, caller);
    assert.deepEqual(holdDisabled, { accepted: false, reason: "disabled" });

    await env.call("setPolicy", { plugins: { "@alice/media": { hold: true } } }, { window: "island" });
    const holdEnabled = await env.call("setHold", { reason: "playing", ttlMs: 30_000 }, caller);
    assert.equal(holdEnabled.accepted, true);
    assert.equal(holdEnabled.expiresAt, env.now() + 30_000);
  } finally {
    await env.stop();
  }
});
