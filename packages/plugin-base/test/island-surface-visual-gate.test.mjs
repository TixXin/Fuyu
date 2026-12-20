import assert from "node:assert/strict";
import { test } from "node:test";
import { Context } from "cordis";
import { IslandSurface } from "../src/app/islandSurface.mjs";
import { Services } from "../src/host/services.mjs";

function setup() {
  let time = 4_000_000;
  const ctx = new Context();
  const services = new Services();
  services.install(ctx);
  const declared = { "@x/p": { commands: ["go"], slots: ["island.page/v1"], permissions: [] } };
  const surface = new IslandSurface({ services, now: () => time, debounceMs: 0, declaredOf: (p) => declared[p] ?? null, tintCooldownMs: 0 });
  surface.install(ctx);
  const call = (method, params, caller = { plugin: "@x/p" }) => services.invoke("island.surface/v1", method, params, caller);
  const live = (kind) => surface.entries.get("@x/p")?.[kind] ?? null;
  return { surface, call, live, advance: (ms) => (time += ms) };
}

test("trail icon alternating every 340ms shows at most one change per 5s and ends on the last value", async () => {
  const env = setup();
  const icons = ["alert-triangle", "bell"];
  const seen = [];
  for (let i = 0; i < 30; i++) {
    await env.call("setTrail", { icon: icons[i % 2], label: "x", command: "go" });
    env.surface.flushVisual();
    const icon = env.live("trail")?.icon ?? null;
    if (seen.at(-1) !== icon) seen.push(icon);
    env.advance(340);
  }
  assert.ok(seen.length <= 3, `visible changes: ${JSON.stringify(seen)}`);
  env.advance(5_000);
  env.surface.flushVisual();
  assert.equal(env.live("trail").icon, icons[29 % 2]);
});

test("side row set/clear toggling is coalesced and a rapid clear-then-set keeps the row", async () => {
  const env = setup();
  await env.call("setSideRow", { icon: "calendar", text: "A" });
  assert.equal(env.live("sideRow").text, "A");
  const visible = [];
  for (let i = 0; i < 8; i++) {
    env.advance(170);
    await env.call("clear", { kinds: ["sideRow"] });
    visible.push(Boolean(env.live("sideRow")));
    env.advance(170);
    await env.call("setSideRow", { icon: "calendar", text: "A" });
    env.surface.flushVisual();
    visible.push(Boolean(env.live("sideRow")));
  }
  assert.ok(visible.every(Boolean));
});

test("badge text alternating during dnd is frozen and applied once after dnd ends", async () => {
  const env = setup();
  await env.call("setBadge", { page: "p", text: "99" });
  await env.call("setPolicy", { dnd: true }, { window: "island" });
  for (let i = 0; i < 6; i++) {
    env.advance(6_000);
    const r = await env.call("setBadge", { page: "p", text: i % 2 ? "!" : "7" });
    assert.equal(r.deferred, true);
    env.surface.flushVisual();
    assert.equal(env.live("badge").text, "99");
  }
  await env.call("setPolicy", { dnd: false }, { window: "island" });
  assert.equal(env.live("badge").text, "!");
});

test("a deferred change is merged to the last value and applied when the gap elapses", async () => {
  const env = setup();
  await env.call("setBadge", { page: "p", text: "1" });
  env.advance(1_000);
  const r = await env.call("setBadge", { page: "p", text: "2" });
  assert.equal(r.accepted, true);
  assert.equal(r.deferred, true);
  env.advance(1_000);
  await env.call("setBadge", { page: "p", text: "3" });
  assert.equal(env.live("badge").text, "1");
  env.advance(3_100);
  env.surface.flushVisual();
  assert.equal(env.live("badge").text, "3");
  env.advance(1_000);
  await env.call("setBadge", { page: "p", text: "4" });
  assert.equal(env.live("badge").text, "3");
});

test("reverting to the visible value cancels the pending change", async () => {
  const env = setup();
  await env.call("setBadge", { page: "p", text: "1" });
  env.advance(500);
  await env.call("setBadge", { page: "p", text: "2" });
  env.advance(500);
  await env.call("setBadge", { page: "p", text: "1" });
  env.advance(10_000);
  env.surface.flushVisual();
  assert.equal(env.live("badge").text, "1");
});
