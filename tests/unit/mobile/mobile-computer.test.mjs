import assert from "node:assert/strict";
import { appendFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createIdentity, decodePairing, MobileClient } from "../../../packages/mobile-client/src/index.mjs";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { actionsV1, fileShelfV1, mediaV1, messagesV1, systemControlV1, timersV1 } from "../../../packages/plugin-services/src/index.mjs";
import { actorOf } from "../../../src/desktop/ui/features/timer/host/index.mjs";
import { weatherCard } from "../../../plugins/v3/official/weather/src/mobileCard.ts";
import { enMobileGrant, zhMobileGrant } from "../../../src/desktop/ui/i18n/sections/settings/pluginMobileGrant.ts";
import { mobileGrantOwners } from "../../../src/desktop/ui/windows/settings/mobileGrantRows.ts";
import { fakeRust, freePort, until, writeGrantsBuiltin } from "./surface-harness.mjs";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/mobile-bridge", import.meta.url));
const ID = "@fuyu/mobile-bridge";
const HOME = "@ann/home";
const scratch = mkdtempSync(join(tmpdir(), "fuyu-mobile-computer-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const HOME_HOST = `import { defineService } from "@fuyu/plugin-base/services";
const fuyuMobileV1 = defineService("fuyu.mobile/v1", { methods: { register: true, unregister: true, respond: true, publish: true }, events: { call: true } });
export function apply(ctx) {
  const mobile = ctx.services.get(fuyuMobileV1);
  const calls = [];
  globalThis.homePlugin = { mobile, calls };
  mobile.on("call", (call) => {
    calls.push(call);
    void mobile.respond({ id: call.id, result: { ok: call.method } });
  });
}
`;

function writeHome(dir) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "host.mjs"), HOME_HOST);
  writeFileSync(join(dir, "package.json"), JSON.stringify({
    name: HOME,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/home",
    engines: { fuyu: ">=0.5.0" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "家", en: "Home" },
      description: { "zh-CN": "家", en: "Home" },
      icon: "icon.png",
      categories: ["utilities"],
      host: "host.mjs",
      mobile: { surfaces: [{ id: "queue", level: "write", methods: ["retry"] }, { id: "lights", level: "control", methods: ["toggle", "dim"] }] },
    },
  }));
}

const TRACK = { available: true, playing: true, audible: true, title: "Clear Day", artist: "Jay", album: "Ye", sourceApp: "Music", sourceFrontmost: false, positionMs: 1000, durationMs: 200000, canSeek: true, canNext: true, canPrevious: true, updatedAt: 5 };
const KEEP = { active: false, agentActive: false, manualActive: false, keepDisplay: false, manualExpiresAt: null, pluginHolders: 0, heldByPlugin: false };

function action(id, overrides = {}) {
  return { id, doc: { title: { "zh-CN": `动作 ${id}`, en: `Action ${id}` } }, summary: { input: "none", risk: "low" }, available: true, enabled: true, imported: null, revoked: null, missingSecrets: [], command: null, ...overrides };
}

function full(definition, methods) {
  const missing = async () => {
    throw Object.assign(new Error("not in this test"), { code: "unsupported" });
  };
  return { ...Object.fromEntries(Object.keys(definition.methods).map((name) => [name, missing])), ...methods };
}

function provideBuiltins(ctx, seen) {
  let track = TRACK;
  let levels = { volume: 0.5, muted: false, brightness: 0.8, brightnessSettable: true };
  let refuseSystem = true;
  const timers = [
    { id: "t1", kind: "countdown", durationMs: 1_500_000, elapsedMs: 0, runningSince: 10, alerted: false },
    { id: "t2", kind: "countdown", durationMs: 60_000, elapsedMs: 0, runningSince: 10, alerted: false, owner: "@x/pomodoro", hidden: true },
  ];
  const snapshot = () => ({ levels, audioOutputs: [{ id: "o1", name: "Speakers", kind: "speaker", isDefault: true }], stats: { cpu: 1, memory: null, network: null, battery: null }, keepAwake: KEEP, at: 7 });
  const media = ctx.services.provide(mediaV1, full(mediaV1, {
    nowPlaying: async () => track,
    playPause: async () => (track = { ...track, playing: !track.playing }),
    next: async () => track,
    previous: async () => track,
    seek: async ({ positionMs }) => (track = { ...track, positionMs }),
  }));
  ctx.services.provide(systemControlV1, full(systemControlV1, {
    snapshot: async () => snapshot(),
    setVolume: async ({ level }) => {
      seen.push(["setVolume", level]);
      if (refuseSystem) throw Object.assign(new Error("no audio grant"), { code: "permission-denied" });
      return (levels = { ...levels, volume: level });
    },
  }));
  ctx.services.provide(timersV1, full(timersV1, {
    list: async () => ({ timers, at: 20 }),
    start: async (params) => {
      seen.push(["start", params]);
      return { timer: timers[0] };
    },
    pause: async ({ id }) => {
      seen.push(["pause", id]);
      return { timer: timers[0] };
    },
  }));
  ctx.services.provide(fileShelfV1, full(fileShelfV1, { list: async () => ({ items: [{ id: "f1", path: "/Users/ann/secret/report.pdf", name: "report.pdf", isDir: false, size: 10, addedAt: 3, pinned: false, missing: false, unreachable: false }] }) }));
  ctx.services.provide(actionsV1, full(actionsV1, {
    list: async () => ({ actions: [action("leave"), action("ask", { summary: { input: "text", risk: "low" } }), action("off", { enabled: false })], broken: [] }),
    run: async (params) => {
      seen.push(["run", params]);
      return { runId: "r1", actionId: params.id, state: "done", output: "bye", shown: [], ai: null, error: null };
    },
  }));
  ctx.services.provide(messagesV1, full(messagesV1, { sources: async () => ({ sources: [] }), notify: async () => ({ id: "n" }), clear: async () => ({ cleared: 0 }) }));
  return { media, allowSystem: () => (refuseSystem = false) };
}

test("the computer page reaches music, sound, timers, files and actions by level, and draws third-party cards", async () => {
  const packed = await pack(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "built"), packDir: join(scratch, "packed") });
  for (const name of ["media/v1", "timers/v1", "file-shelf/v1", "actions/v1"]) assert.ok(packed.manifest.fuyu.inject.optional.includes(name), name);
  const hostDir = join(scratch, "host");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  writeHome(join(hostDir, "home"));
  appendFileSync(join(hostDir, "plugins.yml"), `- id: "${HOME}"\n  source: dev\n  path: ./home\n`);
  const builtinsDir = join(scratch, "builtins");
  writeGrantsBuiltin(builtinsDir);
  const port = await freePort();
  const rust = fakeRust();
  const seen = [];
  const host = await startHost({ dir: hostDir, builtins: builtinsDir, appVersion: "0.5.0", locale: "en", rpc: rust.rpc });
  try {
    const fakes = provideBuiltins(host.ctx, seen);
    await host.settle();
    assert.ok(await until(() => host.status().find((entry) => entry.id === ID)?.state === "running"));
    assert.ok(await until(() => globalThis.homePlugin));
    const call = (method, params) => host.ctx.clients.call(ID, method, params);
    assert.equal((await call("setConfig", { enabled: true, port, discoverable: false })).running, true);
    const code = decodePairing((await call("startPairing")).pairing.code);
    const phone = new MobileClient({ identity: await createIdentity(), deviceId: "phone-computer", deviceName: "Cy's phone", desktop: code.desktop });
    await phone.connect([{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }], { pairingToken: code.token });
    const on = (plugin, surface) => (method, params) => phone.request("surfaces.call", { plugin, surface, method, params });
    const media = on("builtin:media", "media");
    const system = on("builtin:system", "system");
    const timers = on("builtin:timers", "timers");
    const files = on("builtin:file-shelf", "files");
    const actions = on("builtin:actions", "actions");

    const about = await phone.request("desktop.about");
    for (const method of ["surfaces.audit", "surfaces.revoke"]) assert.ok(about.methods.includes(method), method);
    assert.ok(!about.methods.some((method) => /grant/i.test(method)), "the phone has no way to turn a level on");

    const listed = (await phone.request("surfaces.list")).surfaces;
    const levelsOf = (plugin) => Object.fromEntries(listed.find((item) => item.plugin === plugin).methods.map(({ name, level }) => [name, level]));
    assert.deepEqual(listed.map((item) => item.plugin).slice(0, 6), ["builtin:clipboard", "builtin:media", "builtin:system", "builtin:timers", "builtin:file-shelf", "builtin:actions"]);
    assert.deepEqual(levelsOf("builtin:media"), { nowPlaying: "read", playPause: "write", next: "write", previous: "write", seek: "write" });
    assert.deepEqual(levelsOf("builtin:system"), { snapshot: "read", setVolume: "control", setBrightness: "control", setMuted: "control", setAudioOutput: "control", setKeepAwake: "control" });
    assert.deepEqual(levelsOf("builtin:timers"), { list: "read", start: "write", pause: "write", resume: "write", extend: "write", remove: "write", dismissRinging: "write" });
    assert.deepEqual(levelsOf("builtin:file-shelf"), { list: "read", put: "write", putChunk: "write", putDone: "write", putCancel: "write", fetch: "read", fetchChunk: "read", fetchDone: "read" });
    assert.deepEqual(levelsOf("builtin:actions"), { list: "read", run: "control" });
    assert.ok(listed.every((item) => !item.allowed.read), "nothing is granted yet");

    for (const [text, locale] of [[zhMobileGrant, "zh-CN"], [enMobileGrant, "en"]]) {
      const owners = mobileGrantOwners(ID, [], [], text, locale);
      for (const item of listed.filter((entry) => entry.plugin.startsWith("builtin:"))) {
        const owner = owners.find((entry) => entry.pluginId === item.plugin);
        assert.ok(owner, `${item.plugin} has a grant switch in the computer's settings`);
        assert.ok(owner.title.trim() && owner.switches.every((entry) => entry.title.trim() && entry.description.trim()), `${item.plugin} switches are described in ${locale}`);
        for (const level of new Set(item.methods.map((method) => method.level))) {
          assert.ok(level === "read" ? owner.switches.length > 0 : owner.switches.some((entry) => entry.level === level), `${item.plugin} can be granted ${level} in settings`);
        }
        assert.ok(owner.switches.every((entry) => entry.confirm === (entry.level === "control")), `${item.plugin} asks before control`);
      }
    }

    for (const [run, method] of [[media, "nowPlaying"], [system, "snapshot"], [timers, "list"], [files, "list"], [actions, "list"]]) {
      await assert.rejects(run(method), (error) => error.code === "NOT_GRANTED", `${method} needs read`);
    }

    for (const plugin of ["builtin:media", "builtin:system", "builtin:timers", "builtin:file-shelf", "builtin:actions"]) rust.grant(plugin, { read: true });
    assert.ok(await until(async () => (await phone.request("surfaces.list")).surfaces.find((item) => item.plugin === "builtin:actions").allowed.read));
    const playing = await media("nowPlaying");
    assert.equal(playing.title, "Clear Day");
    assert.ok(!("audible" in playing) && !("sourceFrontmost" in playing));
    assert.deepEqual(await system("snapshot"), { levels: { volume: 50, muted: false, brightness: 80, brightnessSettable: true }, outputs: [{ id: "o1", name: "Speakers", kind: "speaker", isDefault: true }], keepAwake: { active: false, manualActive: false, keepDisplay: false, manualExpiresAt: null }, at: 7 });
    assert.deepEqual((await timers("list")).timers.map((timer) => timer.id), ["t1"], "hidden plugin timers stay off the phone");
    assert.deepEqual(await files("list"), { items: [{ id: "f1", name: "report.pdf", isDir: false, size: 10, addedAt: 3, pinned: false, missing: false }], maxBytes: 100 * 1024 * 1024 });
    assert.deepEqual(await actions("list"), { actions: [{ id: "leave", title: { "zh-CN": "动作 leave", en: "Action leave" }, risk: "low" }] });

    await assert.rejects(media("playPause"), (error) => error.code === "NOT_GRANTED", "read does not open write");
    await assert.rejects(timers("pause", { id: "t1" }), (error) => error.code === "NOT_GRANTED");
    rust.grant("builtin:media", { read: true, write: true });
    rust.grant("builtin:timers", { read: true, write: true });
    assert.equal((await media("playPause")).playing, false);
    assert.equal((await media("seek", { positionMs: 5000 })).positionMs, 5000);
    await timers("pause", { id: "t1" });
    await timers("start", { minutes: 5 });
    assert.deepEqual(seen.filter(([name]) => name === "pause" || name === "start"), [["pause", "t1"], ["start", { kind: "countdown", durationMs: 300_000 }]]);
    await assert.rejects(media("seek", { positionMs: -1 }), (error) => error.code === "BAD_PARAMS");

    await assert.rejects(system("setVolume", { level: 30 }), (error) => error.code === "NOT_GRANTED", "write is not enough to change the volume");
    await assert.rejects(actions("run", { id: "leave" }), (error) => error.code === "NOT_GRANTED");
    assert.ok(!seen.some(([name]) => name === "setVolume" || name === "run"));
    rust.grant("builtin:system", { read: true, control: true });
    rust.grant("builtin:actions", { read: true, control: true });
    await assert.rejects(system("setVolume", { level: 30 }), (error) => error.code === "SYSTEM_NOT_GRANTED", "the system grant of Phone remote is a second gate");
    fakes.allowSystem();
    assert.deepEqual(await system("setVolume", { level: 30 }), { volume: 30, muted: false, brightness: 80, brightnessSettable: true });
    assert.deepEqual(seen.filter(([name]) => name === "setVolume").at(-1), ["setVolume", 0.3]);
    assert.deepEqual(await actions("run", { id: "leave" }), { state: "done", output: "bye", error: null });
    assert.deepEqual(seen.find(([name]) => name === "run"), ["run", { id: "leave", surface: "island" }]);
    await assert.rejects(actions("run", { id: "ask" }), (error) => error.code === "NOT_FOUND", "actions that need input are not run from the phone");
    await assert.rejects(actions("run", { id: "off" }), (error) => error.code === "NOT_FOUND");

    assert.deepEqual(await phone.request("surfaces.subscribe", { plugin: "builtin:media", surface: "media" }), { watching: true });
    const changed = new Promise((resolve) => phone.on("surfaces.changed", (data) => data.plugin === "builtin:media" && resolve(data)));
    fakes.media.emit("changed", { ...TRACK, title: "Rainy Day" });
    const pushed = await changed;
    assert.equal(pushed.event, "changed");
    assert.equal(pushed.data.title, "Rainy Day");

    const { mobile, calls } = globalThis.homePlugin;
    assert.deepEqual(await mobile.register({ surface: "queue", card: { kind: "list", title: "Downloads", items: [{ id: "d1", title: "movie.mkv", caption: "failed", action: { method: "retry", label: "Retry" } }] } }), { registered: true });
    assert.deepEqual(await mobile.register({ surface: "lights", card: { kind: "controls", controls: [{ kind: "toggle", id: "hall", label: "Hall", method: "toggle", value: true }, { kind: "slider", id: "dim", label: "Dim", method: "dim", value: 40, min: 0, max: 100, step: 10 }] } }), { registered: true });
    const cards = (await phone.request("surfaces.list")).surfaces.filter((item) => item.plugin === HOME);
    assert.deepEqual(cards.map((item) => [item.surface, item.card.kind, item.allowed.read]), [["queue", "list", false], ["lights", "controls", false]]);
    assert.deepEqual(cards[1].card.controls[1], { kind: "slider", id: "dim", label: "Dim", method: "dim", value: 40, min: 0, max: 100, step: 10 });
    await assert.rejects(on(HOME, "queue")("retry", { id: "d1" }), (error) => error.code === "NOT_GRANTED", "third-party plugins start with nothing granted");
    rust.grant(HOME, { read: true, write: true });
    assert.deepEqual(await on(HOME, "queue")("retry", { id: "d1" }), { ok: "retry" });
    await assert.rejects(on(HOME, "lights")("toggle", { id: "hall", value: false }), (error) => error.code === "NOT_GRANTED", "a write grant does not open a control card");
    rust.grant(HOME, { read: true, write: true, control: true });
    assert.deepEqual(await on(HOME, "lights")("dim", { id: "dim", value: 70 }), { ok: "dim" });
    assert.deepEqual(calls.map((item) => [item.surface, item.method, item.level]), [["queue", "retry", "write"], ["lights", "dim", "control"]]);

    const audit = await phone.request("surfaces.audit");
    assert.ok(audit.entries.length > 0);
    assert.ok(audit.entries.every((entry) => typeof entry.plugin === "string" && !("pluginId" in entry) && entry.device === "Cy's phone"));
    assert.ok(audit.entries.some((entry) => entry.plugin === "builtin:system" && entry.method === "setVolume" && entry.outcome === "denied"));
    assert.ok(audit.entries.some((entry) => entry.plugin === "builtin:actions" && entry.method === "run" && entry.outcome === "succeeded"));

    assert.deepEqual(await phone.request("surfaces.revoke", { plugin: "builtin:media", level: "read" }), { allowed: { read: false, write: false, control: false } });
    await assert.rejects(media("nowPlaying"), (error) => error.code === "NOT_GRANTED", "turning read off on the phone closes the whole surface");
    assert.deepEqual(await phone.request("surfaces.revoke", { plugin: "builtin:system", level: "control" }), { allowed: { read: true, write: false, control: false } });
    await assert.rejects(phone.request("surfaces.revoke", { plugin: "builtin:system", level: "admin" }), (error) => error.code === "BAD_PARAMS");

    phone.close();
    await call("setConfig", { enabled: false });
  } finally {
    delete globalThis.homePlugin;
    await host.stop();
  }
});

test("the phone gateway acts as the user on timers, and nobody else does", () => {
  const SOURCE = Symbol.for("fuyu.plugin-source");
  const TIER = Symbol.for("fuyu.plugin-tier");
  const ctxWith = (options) => ({ loader: { entries: () => [{ options: { id: ID, ...options } }] } });
  assert.equal(actorOf(ctxWith({ [SOURCE]: { source: "market", official: true } }), { plugin: ID }), undefined);
  assert.equal(actorOf(ctxWith({ [SOURCE]: { source: "market" } }), { plugin: ID }), ID, "an unverified market clone is not trusted");
  assert.equal(actorOf(ctxWith({ [SOURCE]: { source: "market", official: true } }), { plugin: ID, window: "settings" }), ID, "its windows stay a plugin");
  assert.equal(actorOf(ctxWith({ [SOURCE]: { source: "local" } }), { plugin: ID }), ID, "a copy installed by hand is not trusted");
  assert.equal(actorOf(ctxWith({ [SOURCE]: { source: "market", official: true }, [TIER]: "restricted" }), { plugin: ID }), ID);
  assert.equal(actorOf(ctxWith({ [SOURCE]: { source: "market", official: true } }), { plugin: "@x/pomodoro" }), "@x/pomodoro");
  assert.equal(actorOf({}, undefined), undefined);
});

test("the weather plugin's phone card is a status card with a fixed icon", () => {
  const state = { config: { units: "celsius" }, primaryPlace: { name: "Shanghai" }, primaryForecast: { current: { temp: 12.4, feels: 10.6, humidity: 80, wind: 5, code: 61, day: 1, mm: 1 } } };
  const card = weatherCard(state);
  assert.equal(card.kind, "status");
  assert.match(card.value, /Shanghai 12°/);
  assert.equal(card.icon, "cloud-rain");
  assert.equal(card.tone, "accent");
  assert.equal(weatherCard({ config: { units: "celsius" }, primaryPlace: null, primaryForecast: null }).kind, "status");
});
