import assert from "node:assert/strict";
import { test } from "node:test";
import { Context } from "cordis";
import { IslandSurface } from "../src/app/islandSurface.mjs";
import { AccessRecord } from "../src/host/access.mjs";
import { Services } from "../src/host/services.mjs";
import { PEER_WINDOW } from "../src/protocol.mjs";

function setupSurface(options = {}) {
  let time = 2_000_000;
  const ctx = new Context();
  const access = new AccessRecord({ versionOf: () => "1.0.0", now: () => time });
  const services = new Services({
    onUse: (plugin, name, member) => access.service(plugin, name, member),
  });
  services.install(ctx);
  const surface = new IslandSurface({ services, now: () => time, debounceMs: 0, ...options });
  const stop = surface.install(ctx);
  const events = [];
  const off = services.get(ctx, { name: "island.surface/v1", methods: {}, events: { changed: true } }).on("changed", (snap) => events.push(snap));
  const call = (method, params, caller) => services.invoke("island.surface/v1", method, params, caller);
  return {
    ctx,
    surface,
    access,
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

test("setTrail validates icon, label, declared command, tone, TTL and clears cleanly", async () => {
  const declared = {
    "@alice/cal": { commands: ["join-meeting"], slots: [], permissions: [] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const caller = { plugin: "@alice/cal" };
    await assert.rejects(() => env.call("setTrail", { icon: "bad icon!", label: "Join", command: "join-meeting" }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("setTrail", { icon: "video", label: "", command: "join-meeting" }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("setTrail", { icon: "video", label: "Join", command: "undeclared" }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("setTrail", { icon: "video", label: "Join", command: "join-meeting", tone: "neon" }, caller), { code: "bad-params" });

    const res = await env.call(
      "setTrail",
      { icon: "video", label: "Join standup", command: "join-meeting", tone: "success", ttlMs: 10_000 },
      caller,
    );
    assert.equal(res.accepted, true);
    assert.equal(res.icon, "video");
    assert.equal(res.label, "Join standup");
    assert.equal(res.command, "join-meeting");
    assert.equal(res.tone, "success");
    assert.equal(res.expiresAt, env.now() + 10_000);

    const snap = await env.call("snapshot", null, { window: "island" });
    assert.equal(snap.plugins.length, 1);
    assert.equal(snap.plugins[0].trail.icon, "video");
    assert.equal(snap.plugins[0].trail.command, "join-meeting");

    env.advance(5_000);
    await env.call("clear", { kinds: ["trail"] }, caller);
    const cleared = await env.call("snapshot", null, { window: "island" });
    assert.equal(cleared.plugins.length, 0);
  } finally {
    await env.stop();
  }
});

test("setSideRow enforces short text, icon, declared command and optional TTL", async () => {
  const declared = {
    "@alice/todo": { commands: ["open-top"], slots: [], permissions: [] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    const caller = { plugin: "@alice/todo" };
    await assert.rejects(() => env.call("setSideRow", { icon: "check", text: "" }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("setSideRow", { icon: "bad/icon", text: "3" }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("setSideRow", { icon: "check", text: "3", command: "nope" }, caller), { code: "bad-params" });

    const res = await env.call(
      "setSideRow",
      { icon: "check", text: "1234567890123456", label: "5 open todos", command: "open-top", tone: "info" },
      caller,
    );
    assert.equal(res.accepted, true);
    assert.equal(res.text.length <= 12, true);
    assert.equal(res.expiresAt, null);

    const snap = await env.call("snapshot", null, { window: "island" });
    assert.equal(snap.plugins[0].sideRow.icon, "check");
    assert.equal(snap.plugins[0].sideRow.command, "open-top");
    assert.equal(snap.plugins[0].sideRow.label, "5 open todos");

    env.advance(30_000);
    const noCmd = await env.call("setSideRow", { icon: "check", text: "5", ttlMs: 5_000 }, caller);
    assert.equal(noCmd.accepted, true);
    assert.equal(noCmd.expiresAt, env.now() + 5_000);
    env.advance(6_000);
    const expired = await env.call("snapshot", null, { window: "island" });
    assert.equal(expired.plugins.length, 0);
  } finally {
    await env.stop();
  }
});

test("setBadge allows only the plugin's own island pages and rejects built-in or foreign pages", async () => {
  const declared = {
    "@alice/notes": { commands: [], slots: ["island.page/v1"], permissions: [] },
    "@bob/mail": { commands: [], slots: ["island.page/v1"], permissions: [] },
    "@carol/noslot": { commands: [], slots: [], permissions: [] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    await env.call(
      "setPolicy",
      {
        ownedPages: {
          "@alice/notes": ["alice-notes-main"],
          "@bob/mail": ["bob-mail-inbox"],
        },
      },
      { window: "island" },
    );

    const alice = { plugin: "@alice/notes" };
    const carol = { plugin: "@carol/noslot" };

    await assert.rejects(() => env.call("setBadge", { page: "carol-page", label: "New" }, carol), { code: "forbidden" });
    await assert.rejects(() => env.call("setBadge", { page: "settings", label: "Fake update" }, alice), { code: "forbidden" });
    await assert.rejects(() => env.call("setBadge", { page: "todo", label: "Hijack" }, alice), { code: "forbidden" });
    await assert.rejects(() => env.call("setBadge", { page: "bob-mail-inbox", label: "Hijack bob" }, alice), { code: "forbidden" });
    await assert.rejects(() => env.call("setBadge", { page: "", label: "Empty" }, alice), { code: "bad-params" });

    const ok = await env.call(
      "setBadge",
      { page: "alice-notes-main", text: "99+extra", label: "3 unread notes", tone: "warning" },
      alice,
    );
    assert.equal(ok.accepted, true);
    assert.equal(ok.page, "alice-notes-main");
    assert.equal(ok.text.length <= 6, true);
    assert.equal(ok.tone, "warning");

    const snap = await env.call("snapshot", null, { window: "island" });
    assert.equal(snap.plugins[0].badge.page, "alice-notes-main");
    assert.equal(snap.plugins[0].badge.label, "3 unread notes");
  } finally {
    await env.stop();
  }
});

test("setTint accepts strict hex colors, rejects invalid colors and raw CSS fields", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/theme" };
    for (const bad of ["red", "rgb(255,0,0)", "var(--color-accent)", "#12345", "#gggggg", "#ff0000;background:url(x)", ""]) {
      await assert.rejects(() => env.call("setTint", { color: bad }, caller), { code: "bad-params" }, `reject ${bad}`);
    }
    await assert.rejects(
      () => env.call("setTint", { color: "#3366ff", className: "evil" }, caller),
      { code: "forbidden" },
    );
    await assert.rejects(
      () => env.call("setTint", { color: "#3366ff", vars: { "--island-fill": "red" } }, caller),
      { code: "forbidden" },
    );
    await assert.rejects(
      () => env.call("setTint", { color: "#3366ff", style: "color:red" }, caller),
      { code: "forbidden" },
    );
    await assert.rejects(
      () => env.call("setTint", { color: "#3366ff", strength: 2 }, caller),
      { code: "bad-params" },
    );

    const shortHex = await env.call("setTint", { color: "#AbC", strength: 0.3 }, caller);
    assert.equal(shortHex.accepted, true);
    assert.equal(shortHex.color, "#aabbcc");
    assert.equal(shortHex.strength, 0.3);

    env.advance(30_000);
    const fullHex = await env.call("setTint", { color: "#FF00AA", ttlMs: 8_000 }, caller);
    assert.equal(fullHex.accepted, true);
    assert.equal(fullHex.color, "#ff00aa");
    assert.equal(fullHex.expiresAt, env.now() + 8_000);

    await env.call("clear", { kinds: ["tint"] }, caller);
    const snap = await env.call("snapshot", null, { window: "island" });
    assert.equal(snap.plugins.length, 0);
  } finally {
    await env.stop();
  }
});

test("restricted host blocks all 4 ambient methods, access record logs calls, and plugin release cleans up", async () => {
  const declared = {
    "@alice/all": { commands: ["go"], slots: ["island.page/v1"], permissions: [] },
  };
  const env = setupSurface({ declaredOf: (plugin) => declared[plugin] ?? null });
  try {
    await env.call("setPolicy", { ownedPages: { "@alice/all": ["alice-page"] } }, { window: "island" });
    const restricted = { plugin: "@alice/all", window: PEER_WINDOW };
    await assert.rejects(() => env.call("setTrail", { icon: "video", label: "Join", command: "go" }, restricted), { code: "restricted" });
    await assert.rejects(() => env.call("setSideRow", { icon: "check", text: "1" }, restricted), { code: "restricted" });
    await assert.rejects(() => env.call("setBadge", { page: "alice-page", label: "New" }, restricted), { code: "restricted" });
    await assert.rejects(() => env.call("setTint", { color: "#112233" }, restricted), { code: "restricted" });

    const caller = { plugin: "@alice/all" };
    await env.call("setTrail", { icon: "video", label: "Join", command: "go" }, caller);
    await env.call("setSideRow", { icon: "check", text: "1", command: "go" }, caller);
    await env.call("setBadge", { page: "alice-page", text: "2", label: "2 items" }, caller);
    await env.call("setTint", { color: "#112233" }, caller);

    const record = env.access.summary("@alice/all").kinds.services.find((item) => item.name === "island.surface/v1");
    assert.ok(record);
    assert.deepEqual(record.detail, ["setBadge", "setSideRow", "setTint", "setTrail"]);

    const scopedOther = await env.call("snapshot", null, { plugin: "@bob/other" });
    assert.equal(scopedOther.plugins.length, 0);

    const beforeEvents = env.events.length;
    env.surface.release("@alice/all");
    assert.ok(env.events.length > beforeEvents);
    const afterRelease = await env.call("snapshot", null, { window: "island" });
    assert.equal(afterRelease.plugins.length, 0);
  } finally {
    await env.stop();
  }
});
