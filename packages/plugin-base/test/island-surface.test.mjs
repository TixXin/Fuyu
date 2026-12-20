import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { Context } from "cordis";
import { IslandSurface } from "../src/app/islandSurface.mjs";
import { startHost } from "../src/host/kernel.mjs";
import { Services } from "../src/host/services.mjs";
import { PEER_WINDOW } from "../src/protocol.mjs";
import { defineService } from "../src/services.mjs";

const islandSurfaceV1 = defineService("island.surface/v1", {
  methods: {
    setLine: true,
    setGlow: true,
    setProgress: true,
    setHoverCard: true,
    requestReveal: true,
    clear: true,
    snapshot: true,
    setPolicy: true,
  },
  events: { changed: true },
});

const scratch = mkdtempSync(join(tmpdir(), "fuyu-island-surface-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function setupSurface(options = {}) {
  let time = 100_000;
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

test("setLine, setGlow, setProgress, setHoverCard cap priorities and validate inputs", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/demo" };
    const longText = "a".repeat(90);
    const ambient = await env.call("setLine", { text: `  ${longText}  `, level: "ambient", icon: "clock" }, caller);
    assert.equal(ambient.accepted, true);
    assert.equal(ambient.priority, 25);
    assert.equal(ambient.text.length, 64);

    const active = await env.call("setLine", { text: "Running build", level: "active" }, caller);
    assert.equal(active.priority, 32);

    const urgent = await env.call("setLine", { text: "Build failed", level: "urgent", command: "retry", ttlMs: 5_000 }, caller);
    assert.equal(urgent.priority, 48);
    assert.ok(urgent.priority < 50);

    await assert.rejects(() => env.call("setLine", { text: "   " }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("setLine", { text: "ok", level: "critical" }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("setLine", { text: "ok", icon: "bad icon!" }, caller), { code: "bad-params" });

    const steady = await env.call("setGlow", { tone: "success" }, caller);
    assert.equal(steady.priority, 35);
    assert.ok(steady.priority < 50);
    const pulsing = await env.call("setGlow", { tone: "danger", pulse: true, ttlMs: 2_000 }, caller);
    assert.equal(pulsing.priority, 42);
    assert.ok(pulsing.priority < 50);
    await assert.rejects(() => env.call("setGlow", { tone: "#ff0000" }, caller), { code: "bad-params" });

    await env.call("setProgress", { value: 0.45, label: "Uploading" }, caller);
    await env.call("setProgress", { startedAt: 100_000, durationMs: 60_000 }, caller);
    await assert.rejects(() => env.call("setProgress", { value: 1.5 }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("setProgress", {}, caller), { code: "bad-params" });

    await env.call(
      "setHoverCard",
      {
        title: "CI Pipeline",
        subtitle: "3 checks running",
        badge: "main",
        chips: ["ci-bar"],
        urgent: false,
        action: { label: "Retry", command: "retry", icon: "play" },
        secondaryAction: { label: "Open", command: "open", icon: "open" },
      },
      caller,
    );
    await assert.rejects(() => env.call("setHoverCard", { title: "" }, caller), { code: "bad-params" });
    await assert.rejects(() => env.call("setHoverCard", { title: "ok", action: { label: "Go", command: "go", icon: "bad" } }, caller), { code: "bad-params" });

    const snap = await env.call("snapshot", null, { window: "island" });
    assert.equal(snap.plugins.length, 1);
    assert.equal(snap.plugins[0].plugin, "@alice/demo");
    assert.equal(snap.plugins[0].line.text, "Build failed");
    assert.equal(snap.plugins[0].glow.tone, "danger");
    assert.equal(snap.plugins[0].progress.durationMs, 60_000);
    assert.equal(snap.plugins[0].hoverCard.title, "CI Pipeline");
    assert.equal(snap.plugins[0].hoverCard.chips, "ci-bar");

    env.advance(5_001);
    const expired = await env.call("snapshot", null, { window: "island" });
    assert.equal(expired.plugins[0].line, null);
    assert.equal(expired.plugins[0].glow, null);
    assert.equal(expired.plugins[0].hoverCard.title, "CI Pipeline");
  } finally {
    await env.stop();
  }
});

test("requestReveal enforces holdMs cap, 30s cooldown, policy switches, and clear preserves cooldown", async () => {
  const env = setupSurface();
  try {
    const caller = { plugin: "@alice/alert" };
    await env.call("setPolicy", { allowReveal: true, defaultReveal: false, plugins: {} }, { window: "island" });
    const denied = await env.call("requestReveal", { reason: "due", holdMs: 25_000 }, caller);
    assert.deepEqual(denied, { accepted: false, reason: "disabled" });

    await assert.rejects(() => env.call("setPolicy", { defaultReveal: true }, caller), { code: "forbidden" });

    await env.call("setPolicy", { allowReveal: true, defaultReveal: false, plugins: { "@alice/alert": { reveal: true } } }, { window: "island" });
    const first = await env.call("requestReveal", { reason: "due", holdMs: 25_000 }, caller);
    assert.equal(first.accepted, true);
    assert.equal(first.holdMs, 10_000);

    await env.call("clear", { kinds: ["reveal"] }, caller);
    const tooSoon = await env.call("requestReveal", { reason: "again" }, caller);
    assert.equal(tooSoon.accepted, false);
    assert.equal(tooSoon.reason, "rate-limited");
    assert.ok(tooSoon.retryAfterMs > 0 && tooSoon.retryAfterMs <= 30_000);

    env.advance(30_000);
    const second = await env.call("requestReveal", { reason: "later", holdMs: 2_000 }, caller);
    assert.equal(second.accepted, true);
    assert.equal(second.holdMs, 2_000);
  } finally {
    await env.stop();
  }
});

test("per-plugin write rate limit, partial clear, debounced changed event, and restricted host block", async () => {
  const env = setupSurface({ debounceMs: 40, rateMax: 3, rateWindowMs: 10_000 });
  try {
    const caller = { plugin: "@alice/burst" };
    const events = [];
    const client = env.services.get(env.ctx, islandSurfaceV1);
    const off = client.on("changed", (snap) => events.push(snap));

    await env.call("setLine", { text: "one" }, caller);
    await env.call("setLine", { text: "two" }, caller);
    await env.call("setGlow", { tone: "info" }, caller);
    await assert.rejects(() => env.call("setLine", { text: "four" }, caller), { code: "rate-limited" });

    await new Promise((resolve) => setTimeout(resolve, 70));
    assert.ok(events.length <= 2);
    assert.equal(events[events.length - 1].plugins[0].line.text, "two");
    assert.equal(events[events.length - 1].plugins[0].glow.tone, "info");

    await env.call("clear", { kinds: ["line"] }, caller);
    const afterPartial = await env.call("snapshot", null, { window: "island" });
    assert.equal(afterPartial.plugins[0].line, null);
    assert.equal(afterPartial.plugins[0].glow.tone, "info");

    await env.call("clear", {}, caller);
    const afterAll = await env.call("snapshot", null, { window: "island" });
    assert.deepEqual(afterAll.plugins, []);

    const peer = { window: PEER_WINDOW, plugin: "@manual/untrusted" };
    await assert.rejects(() => env.call("setLine", { text: "hi" }, peer), { code: "restricted" });
    await assert.rejects(() => env.call("setGlow", { tone: "accent" }, peer), { code: "restricted" });
    await assert.rejects(() => env.call("snapshot", null, peer), { code: "restricted" });

    await off();
  } finally {
    await env.stop();
  }
});

test("startHost installs island.surface/v1, validates declared commands, and clears on plugin stop", async () => {
  const dir = join(scratch, "host-unload");
  const pluginDir = join(dir, "packages", "@alice", "surface-demo");
  mkdirSync(pluginDir, { recursive: true });
  writeFileSync(join(pluginDir, "icon.svg"), "<svg xmlns='http://www.w3.org/2000/svg'/>");
  writeFileSync(
    join(pluginDir, "package.json"),
    JSON.stringify({
      name: "@alice/surface-demo",
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:alice/surface-demo",
      engines: { fuyu: ">=0.3.18-beta.1" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "示例", en: "Demo" },
        description: { "zh-CN": "岛面示例", en: "Surface demo" },
        icon: "icon.svg",
        categories: ["utilities"],
        host: "host.mjs",
        inject: { required: ["island.surface/v1"] },
        commands: [{ id: "ping", title: { "zh-CN": "测试", en: "Ping" } }],
      },
    }),
  );
  writeFileSync(
    join(pluginDir, "host.mjs"),
    `import { defineService } from "@fuyu/plugin-base/services";
const surfaceV1 = defineService("island.surface/v1", {
  methods: { setLine: true, setGlow: true, setProgress: true, setHoverCard: true, requestReveal: true, clear: true, snapshot: true, setPolicy: true },
  events: { changed: true },
});
export const inject = ["island.surface/v1"];
export async function apply(ctx) {
  const surface = ctx.services.get(surfaceV1);
  await surface.setLine({ text: "Hello from plugin", command: "ping", level: "active" });
  try {
    await surface.setLine({ text: "Bad cmd", command: "undeclared" });
  } catch (error) {
    globalThis.__surfaceBadCmdCode = error?.code ?? null;
  }
}
`,
  );
  writeFileSync(join(dir, "plugins.yml"), '- id: "@alice/surface-demo"\n  source: market\n');

  const host = await startHost({ dir, appVersion: "0.3.18-beta.1", memorySampling: false });
  try {
    await host.settle();
    const surface = host.ctx.services.get(islandSurfaceV1);
    let before = await surface.snapshot();
    for (let i = 0; i < 40 && before.plugins.length === 0; i += 1) {
      await new Promise((resolve) => setTimeout(resolve, 25));
      before = await surface.snapshot();
    }
    assert.equal(before.plugins.length, 1);
    assert.equal(before.plugins[0].plugin, "@alice/surface-demo");
    assert.equal(before.plugins[0].line.text, "Hello from plugin");
    assert.equal(globalThis.__surfaceBadCmdCode, "bad-params");

    const entry = [...host.ctx.loader.entries()].find((item) => item.options?.id === "@alice/surface-demo");
    assert.ok(entry);
    await entry.dispose();

    const afterStop = await surface.snapshot();
    assert.deepEqual(afterStop.plugins, []);
  } finally {
    delete globalThis.__surfaceBadCmdCode;
    await host.stop();
  }
});
