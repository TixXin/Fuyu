import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createIdentity, decodePairing, MobileClient } from "../../../packages/mobile-client/src/index.mjs";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { computerControlV1, messagesV1 } from "../../../packages/plugin-services/src/index.mjs";
import { DIRECT_CAPTURE_BYTES, RELAY_CAPTURE_BYTES, desktopSurface } from "../../../plugins/v3/official/mobile-bridge/src/desktopSurface.ts";
import { fakeRust, freePort, until, writeGrantsBuiltin } from "./surface-harness.mjs";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/mobile-bridge", import.meta.url));
const ID = "@fuyu/mobile-bridge";
const OWNER = "builtin:desktop";
const scratch = mkdtempSync(join(tmpdir(), "fuyu-mobile-desktop-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const FRAME = { x: 100, y: 50, width: 200, height: 400 };
const WINDOWS = [
  { windowId: 3, pid: 30, appName: "Dock", bundleOrExe: "com.apple.dock", title: "", bounds: { x: 0, y: 0, width: 10, height: 10 }, isFocused: false, isMinimized: false, restricted: false },
  { windowId: 9, pid: 90, appName: "1Password", bundleOrExe: "com.1password.1password", title: "Vault", bounds: { x: 0, y: 0, width: 800, height: 600 }, isFocused: false, isMinimized: false, restricted: true },
  { windowId: 7, pid: 70, appName: "Calculator", bundleOrExe: "com.apple.calculator", title: "Calculator", bounds: FRAME, isFocused: true, isMinimized: false, restricted: false },
];

const base64Of = (bytes) => Buffer.alloc(bytes, 7).toString("base64");

function fakeComputer(bytesPerPixel = 200) {
  const state = { locked: false, granted: false, generation: 0, stoppedUntil: 0, acted: [], captures: [] };
  const service = {
    permissions: async () => ({ readDeclared: true, controlDeclared: true, controlGranted: state.granted }),
    listWindows: async () => ({ windows: WINDOWS }),
    snapshot: async ({ windowId }) => {
      if (state.locked) throw Object.assign(new Error("locked"), { code: "SCREEN_LOCKED" });
      if (!WINDOWS.some((window) => window.windowId === windowId)) throw Object.assign(new Error("gone"), { code: "WINDOW_GONE" });
      state.generation += 1;
      return {
        generationId: `g${state.generation}`,
        windowId,
        takenAt: 100 + state.generation,
        elapsedMs: 12,
        truncated: false,
        nodes: [
          { ref: "@1", role: "button", name: "7", bounds: { x: 110, y: 250, width: 40, height: 40 }, actions: ["press", "focus"], enabled: true, focused: false },
          { ref: "@2", role: "secureTextField", name: "PIN", value: "hunter2", bounds: { x: 110, y: 60, width: 180, height: 20 }, actions: ["setValue", "focus"], enabled: true, focused: false },
          { ref: "@3", role: "staticText", name: "0", value: "0", bounds: { x: 110, y: 80, width: 180, height: 40 }, actions: [], enabled: true, focused: false },
          { ref: "@4", role: "button", name: "Off screen", bounds: { x: 900, y: 900, width: 40, height: 40 }, actions: ["press", "keyCombo"], enabled: false, focused: false },
        ],
      };
    },
    captureWindow: async ({ windowId, maxWidth, quality }) => {
      state.captures.push({ windowId, maxWidth, quality });
      return { mime: "image/jpeg", width: maxWidth, height: maxWidth * 2, base64: base64Of(maxWidth * bytesPerPixel) };
    },
    act: async (params) => {
      if (!state.granted || state.stoppedUntil > Date.now()) return { ok: false, errorCode: "NO_PERMISSION" };
      if (params.generationId !== `g${state.generation}`) return { ok: false, errorCode: "STALE_REF" };
      state.acted.push(params);
      return { ok: true, mode: "background" };
    },
    stop: async () => {
      state.stoppedUntil = Date.now() + 30_000;
      return { stopped: true, until: state.stoppedUntil };
    },
  };
  return { state, service };
}

test("the phone sees windows, captures one, presses through a fresh snapshot and stops the computer", async () => {
  const packed = await pack(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "built"), packDir: join(scratch, "packed") });
  assert.ok(packed.manifest.fuyu.inject.optional.includes("computer-control/v1"));
  for (const permission of ["computer:read", "computer:control"]) assert.ok(packed.manifest.fuyu.permissions.includes(permission), permission);
  const hostDir = join(scratch, "host");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  const builtinsDir = join(scratch, "builtins");
  writeGrantsBuiltin(builtinsDir);
  const port = await freePort();
  const rust = fakeRust();
  const computer = fakeComputer();
  const host = await startHost({ dir: hostDir, builtins: builtinsDir, appVersion: "0.5.0", locale: "en", rpc: rust.rpc });
  try {
    host.ctx.services.provide(computerControlV1, computer.service);
    host.ctx.services.provide(messagesV1, { sources: async () => ({ sources: [] }), notify: async () => ({ id: "n" }), clear: async () => ({ cleared: 0 }) });
    await host.settle();
    assert.ok(await until(() => host.status().find((entry) => entry.id === ID)?.state === "running"));
    const call = (method, params) => host.ctx.clients.call(ID, method, params);
    assert.equal((await call("setConfig", { enabled: true, port, discoverable: false })).running, true);
    const code = decodePairing((await call("startPairing")).pairing.code);
    const phone = new MobileClient({ identity: await createIdentity(), deviceId: "phone-desktop", deviceName: "Cy's phone", desktop: code.desktop });
    await phone.connect([{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }], { pairingToken: code.token });
    const desktop = (method, params) => phone.request("surfaces.call", { plugin: OWNER, surface: "desktop", method, params });

    const listed = (await phone.request("surfaces.list")).surfaces.find((item) => item.plugin === OWNER);
    assert.deepEqual(Object.fromEntries(listed.methods.map(({ name, level }) => [name, level])), { status: "control", windows: "control", snapshot: "control", capture: "control", act: "control", stop: "control" });
    assert.deepEqual(listed.allowed, { read: false, write: false, control: false });
    for (const method of ["status", "windows", "capture", "snapshot", "stop"]) {
      await assert.rejects(desktop(method, { windowId: 7 }), (error) => error.code === "NOT_GRANTED", `${method} needs the control level`);
    }
    assert.equal(computer.state.captures.length, 0, "nothing is captured before the computer allows it");

    rust.grant(OWNER, { read: true, control: true });
    assert.ok(await until(async () => (await phone.request("surfaces.list")).surfaces.find((item) => item.plugin === OWNER).allowed.control));
    assert.deepEqual(await desktop("status"), { available: true, canAct: false, stoppedMs: 0 });
    assert.deepEqual((await desktop("windows")).windows, [
      { windowId: 7, app: "Calculator", title: "Calculator", focused: true, minimized: false, restricted: false, width: 200, height: 400 },
      { windowId: 9, app: "1Password", title: "Vault", focused: false, minimized: false, restricted: true, width: 800, height: 600 },
    ]);

    const shot = await desktop("capture", { windowId: 7 });
    assert.equal(shot.mime, "image/jpeg");
    assert.ok(shot.bytes <= DIRECT_CAPTURE_BYTES);
    assert.deepEqual(computer.state.captures, [{ windowId: 7, maxWidth: 1600, quality: 70 }], "the LAN gets one sharp capture");

    const first = await desktop("snapshot", { windowId: 7 });
    assert.equal(first.generationId, "g1");
    assert.deepEqual(first.nodes.map((node) => node.ref), ["@1", "@2", "@4"]);
    assert.deepEqual(first.nodes[0], { ref: "@1", role: "button", name: "7", box: { x: 0.05, y: 0.5, w: 0.2, h: 0.1 }, actions: ["press", "focus"], enabled: true });
    assert.ok(!("value" in first.nodes[1]), "secure fields never send their value");
    assert.deepEqual(first.nodes[2].actions, ["press"]);
    assert.equal(first.nodes[2].box, null);

    await assert.rejects(desktop("act", { windowId: 7, generationId: "g1", ref: "@1", action: "press" }), (error) => error.code === "COMPUTER_NOT_GRANTED", "desktop control is a second gate on the computer");
    computer.state.granted = true;
    assert.equal((await desktop("status")).canAct, true);
    const second = await desktop("snapshot", { windowId: 7 });
    await assert.rejects(desktop("act", { windowId: 7, generationId: first.generationId, ref: "@1", action: "press" }), (error) => error.code === "STALE_REF");
    assert.deepEqual(await desktop("act", { windowId: 7, generationId: second.generationId, ref: "@1", action: "press" }), { ok: true, mode: "background" });
    assert.deepEqual(computer.state.acted, [{ generationId: "g2", windowId: 7, ref: "@1", action: "press" }]);
    await assert.rejects(desktop("act", { windowId: 7, generationId: "g2", ref: "@1", action: "keyCombo" }), (error) => error.code === "BAD_PARAMS");
    await assert.rejects(desktop("act", { windowId: 7, generationId: "g2", ref: "@2", action: "setValue" }), (error) => error.code === "BAD_PARAMS", "setValue needs a value");

    const stopped = await desktop("stop");
    assert.equal(stopped.stopped, true);
    assert.ok(stopped.stoppedMs > 29_000 && stopped.stoppedMs <= 30_000, "the stop answers with the time left, not the computer clock");
    await assert.rejects(desktop("act", { windowId: 7, generationId: "g2", ref: "@1", action: "press" }), (error) => error.code === "STOPPED");
    assert.equal(computer.state.acted.length, 1, "nothing reaches the computer after a stop");
    const left = (await desktop("status")).stoppedMs;
    assert.ok(left > 0 && left <= stopped.stoppedMs);

    const audit = (await phone.request("surfaces.audit")).entries.filter((entry) => entry.plugin === OWNER);
    const methods = new Set(audit.map((entry) => entry.method));
    for (const method of ["windows", "snapshot", "capture", "act", "stop"]) assert.ok(methods.has(method), `${method} is in the log`);
    assert.ok(audit.some((entry) => entry.method === "act" && entry.outcome === "succeeded"));
    assert.ok(audit.some((entry) => entry.method === "act" && entry.outcome === "failed"));
    assert.ok(!audit.some((entry) => entry.method === "status" && entry.outcome !== "denied"), "the plain status check is not logged once granted");

    assert.deepEqual(await phone.request("surfaces.revoke", { plugin: OWNER, level: "read" }), { allowed: { read: false, write: false, control: false } });
    await assert.rejects(desktop("windows"), (error) => error.code === "NOT_GRANTED", "turning it off on the phone closes the whole view");

    phone.close();
    await call("setConfig", { enabled: false });
  } finally {
    await host.stop();
  }
});

test("while the computer is locked the desktop view only says so", async () => {
  const { state, service } = fakeComputer();
  const surface = desktopSurface(service);
  const run = (method, params = {}) => surface.methods[method].run(params, { deviceId: "p", link: "lan" });
  state.locked = true;
  for (const [method, params] of [["windows"], ["capture", { windowId: 7 }], ["snapshot", { windowId: 7 }]]) {
    await assert.rejects(run(method, params), (error) => error.code === "SCREEN_LOCKED", method);
  }
  assert.deepEqual(state.captures, []);
  state.locked = false;
  assert.equal((await run("windows")).windows.length, 2);
  assert.equal((await run("capture", { windowId: 7 })).windowId, 7);
});

test("captures shrink over the relay until they fit and refuse when they never do", async () => {
  const run = (surface, link) => surface.methods.capture.run({ windowId: 7 }, { deviceId: "p", link });
  const small = fakeComputer(200);
  const relayed = await run(desktopSurface(small.service), "relay");
  assert.deepEqual(small.state.captures.map((item) => item.maxWidth), [960, 720, 480]);
  assert.ok(relayed.bytes <= RELAY_CAPTURE_BYTES);
  assert.equal(relayed.width, 480);

  const unknown = fakeComputer(200);
  await run(desktopSurface(unknown.service), null);
  assert.deepEqual(unknown.state.captures.map((item) => item.maxWidth), [960, 720, 480], "an unknown link counts as the relay");

  const huge = fakeComputer(2000);
  await assert.rejects(run(desktopSurface(huge.service), "relay"), (error) => error.code === "TOO_LARGE");

  await assert.rejects(run(desktopSurface(null), "lan"), (error) => error.code === "UNAVAILABLE");
  const refused = desktopSurface({ ...small.service, captureWindow: async () => Promise.reject(Object.assign(new Error("no"), { code: "NO_PERMISSION" })) });
  await assert.rejects(run(refused, "lan"), (error) => error.code === "OS_NOT_ALLOWED", "missing screen recording reads as a computer setting");
  const undeclared = desktopSurface({ ...small.service, listWindows: async () => Promise.reject(Object.assign(new Error("no"), { code: "permission-undeclared" })) });
  await assert.rejects(undeclared.methods.windows.run({}, { deviceId: "p", link: "lan" }), (error) => error.code === "COMPUTER_NOT_GRANTED");
});
