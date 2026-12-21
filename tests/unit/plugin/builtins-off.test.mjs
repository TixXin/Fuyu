import assert from "node:assert/strict";
import { createHook } from "node:async_hooks";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const catalog = JSON.parse(readFileSync(join(BUILTINS, "builtins.json"), "utf8"));
const RUST_WRITES = (off) => (off.length ? off.map((id) => `- id: ${id}\n  disabled: true\n`).join("") : "[]\n");
const COUNTED = ["timers", "listeners", "services", "clients"];
const HANDLES = new Set(["Timeout", "Immediate", "FSEventWrap", "StatWatcher", "TCPServerWrap", "TCPSocketWrap", "PipeWrap", "ProcessWrap", "UDPWrap"]);

const cleanup = [];
const chokidarThrottles = new Set();
const throttleHook = createHook({
  init(id, type) {
    if (type !== "Timeout") return;
    const stack = new Error().stack ?? "";
    if (stack.includes("chokidar") && stack.includes("FSWatcher._throttle")) chokidarThrottles.add(id);
  },
  after(id) {
    chokidarThrottles.delete(id);
  },
  destroy(id) {
    chokidarThrottles.delete(id);
  },
});
throttleHook.enable();
after(async () => {
  throttleHook.disable();
  chokidarThrottles.clear();
  for (const step of cleanup.reverse()) await step();
});

const tick = () => new Promise((resolve) => setImmediate(resolve));

async function waitForStatus(host, check) {
  if (check(host.status())) return;
  await new Promise((resolve) => {
    let off = () => {};
    const inspect = (list) => {
      if (!check(list)) return;
      off();
      resolve();
    };
    off = host.watchStatus((list) => inspect(list), 50);
    inspect(host.status());
  });
}

function handles() {
  const counts = new Map();
  for (const type of process.getActiveResourcesInfo()) if (HANDLES.has(type)) counts.set(type, (counts.get(type) ?? 0) + 1);
  if (chokidarThrottles.size > 0 && counts.has("Timeout")) {
    const adjusted = Math.max(0, counts.get("Timeout") - chokidarThrottles.size);
    if (adjusted > 0) counts.set("Timeout", adjusted);
    else counts.delete("Timeout");
  }
  return counts;
}

async function settledHandles(host) {
  await host.settle();
  host.saveAccess();
  await tick();
  await tick();
  return handles();
}

async function hostOn(builtins, dir) {
  writeFileSync(join(dir, "plugins.yml"), RUST_WRITES([]));
  const host = await startHost({ dir, builtins, watch: true });
  cleanup.push(() => host.stop());
  await host.settle();
  return host;
}

async function switchTo(host, dir, off) {
  writeFileSync(join(dir, "plugins.yml"), RUST_WRITES(off));
  const want = (plugin) => (off.includes(plugin.id) ? plugin.state === "disabled" : plugin.state !== "disabled");
  await waitForStatus(host, (list) => list.every(want));
  await host.settle();
}

async function residueAfterOff(host, dir, id) {
  const found = [];
  await switchTo(host, dir, [id]);
  const before = await settledHandles(host);
  await switchTo(host, dir, []);
  if (host.status().find((plugin) => plugin.id === id)?.state === "dormant") await host.activation.activate(id, "check");
  const back = host.status().find((plugin) => plugin.id === id);
  if (back?.state !== "running") found.push(`${id} is ${back?.state ?? "missing"} after it is switched back on`);
  await switchTo(host, dir, [id]);
  const status = host.status().find((plugin) => plugin.id === id);
  if (status?.state !== "disabled") found.push(`${id} is ${status?.state ?? "missing"}, not disabled`);
  for (const key of COUNTED) {
    if ((status?.usage?.[key] ?? 0) !== 0) found.push(`${id} still has ${status.usage[key]} ${key}`);
  }
  for (const service of host.services()) {
    if (service.plugin === id) found.push(`${id} still provides ${service.name}`);
  }
  for (const client of host.clients()) {
    if (client.plugin === id) found.push(`${id} still has the window file ${client.path}`);
  }
  const afterwards = await settledHandles(host);
  for (const [type, count] of afterwards) {
    if (count > (before.get(type) ?? 0)) found.push(`${id} left ${count - (before.get(type) ?? 0)} ${type} behind after one round of on and off`);
  }
  await switchTo(host, dir, []);
  return found;
}

test("every built-in plugin, switched off, is disabled with no timers, listeners, services, window files or handles left", { timeout: 120_000 }, async () => {
  const dir = mkdtempSync(join(tmpdir(), "builtins-off-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const host = await hostOn(BUILTINS, dir);
  const residue = [];
  for (const plugin of catalog.plugins) {
    if (plugin.kind === "essential") continue;
    residue.push(...(await residueAfterOff(host, dir, plugin.id)));
  }
  assert.deepEqual(residue, []);
});

test("settle returns only after the host has reread a changed configuration, so its reread timers are not counted as a plugin's", { timeout: 30_000 }, async () => {
  const root = mkdtempSync(join(tmpdir(), "builtins-off-reread-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));
  const builtins = join(root, "builtins");
  const dir = join(root, "data");
  mkdirSync(join(builtins, "quiet", "host"), { recursive: true });
  mkdirSync(dir);
  writeFileSync(join(builtins, "builtins.json"), JSON.stringify({ format: 1, plugins: [{ id: "quiet", root: "quiet", host: "host/index.mjs" }] }));
  writeFileSync(join(builtins, "quiet", "host", "index.mjs"), 'export const name = "quiet";\nexport function apply() {}\n');
  const host = await hostOn(builtins, dir);
  const before = (await settledHandles(host)).get("Timeout") ?? 0;
  await switchTo(host, dir, ["quiet"]);
  assert.equal(host.status().find((plugin) => plugin.id === "quiet")?.state, "disabled");
  assert.equal((await settledHandles(host)).get("Timeout") ?? 0, before);
});

test("settle flushes internal status-watcher debounce timers so an immediate handle check sees no extra Timeout", { timeout: 30_000 }, async () => {
  const root = mkdtempSync(join(tmpdir(), "builtins-off-debounce-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));
  const builtins = join(root, "builtins");
  const dir = join(root, "data");
  mkdirSync(join(builtins, "quiet", "host"), { recursive: true });
  mkdirSync(dir);
  writeFileSync(join(builtins, "builtins.json"), JSON.stringify({ format: 1, plugins: [{ id: "quiet", root: "quiet", host: "host/index.mjs" }] }));
  writeFileSync(join(builtins, "quiet", "host", "index.mjs"), 'export const name = "quiet";\nexport function apply() {}\n');
  writeFileSync(join(dir, "plugins.yml"), RUST_WRITES([]));
  const host = await startHost({ dir, builtins, watch: false });
  cleanup.push(() => host.stop());
  await host.settle();
  const baseline = handles().get("Timeout") ?? 0;
  assert.equal(baseline, 0);
  writeFileSync(join(dir, "plugins.yml"), RUST_WRITES(["quiet"]));
  await host.reapplyConfig();
  await host.settle();
  assert.equal(host.status().find((plugin) => plugin.id === "quiet")?.state, "disabled");
  assert.equal(handles().get("Timeout") ?? 0, baseline);
});

test("the check finds what a plugin leaves behind when it goes around ctx", { timeout: 30_000 }, async () => {
  const root = mkdtempSync(join(tmpdir(), "builtins-off-leaky-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));
  const builtins = join(root, "builtins");
  const dir = join(root, "data");
  mkdirSync(join(builtins, "leaky", "host"), { recursive: true });
  mkdirSync(join(builtins, "tidy", "host"), { recursive: true });
  mkdirSync(dir);
  writeFileSync(join(builtins, "builtins.json"), JSON.stringify({ format: 1, plugins: [{ id: "leaky", root: "leaky", host: "host/index.mjs" }, { id: "tidy", root: "tidy", host: "host/index.mjs" }] }));
  writeFileSync(join(builtins, "leaky", "host", "index.mjs"), 'export const name = "leaky";\nexport function apply() {\n  (globalThis.leakyTimers ??= []).push(setInterval(() => {}, 60_000));\n}\n');
  writeFileSync(join(builtins, "tidy", "host", "index.mjs"), 'export const name = "tidy";\nexport function apply(ctx) {\n  ctx.setInterval(() => {}, 60_000);\n}\n');
  cleanup.push(() => (globalThis.leakyTimers ?? []).forEach(clearInterval));
  const host = await hostOn(builtins, dir);
  assert.deepEqual(await residueAfterOff(host, dir, "tidy"), []);
  const leaky = await residueAfterOff(host, dir, "leaky");
  assert.equal(leaky.length, 1, leaky.join("\n"));
  assert.match(leaky[0], /^leaky left 1 Timeout behind/);
});

test("a built-in plugin disabled at startup is never imported until it is switched on", { timeout: 30_000 }, async () => {
  const root = mkdtempSync(join(tmpdir(), "builtins-off-lazy-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));
  const builtins = join(root, "builtins");
  const dir = join(root, "data");
  mkdirSync(join(builtins, "sleeping", "host"), { recursive: true });
  mkdirSync(join(builtins, "awake", "host"), { recursive: true });
  mkdirSync(dir);
  writeFileSync(
    join(builtins, "builtins.json"),
    JSON.stringify({
      format: 1,
      plugins: [
        { id: "sleeping", root: "sleeping", host: "host/index.mjs" },
        { id: "awake", root: "awake", host: "host/index.mjs" },
      ],
    }),
  );
  const marker = `lazyLoaded_${process.pid}_${Date.now()}`;
  writeFileSync(
    join(builtins, "sleeping", "host", "index.mjs"),
    `globalThis.${marker} = (globalThis.${marker} ?? 0) + 1;\nexport const name = "sleeping";\nexport function apply() {}\n`,
  );
  writeFileSync(
    join(builtins, "awake", "host", "index.mjs"),
    'export const name = "awake";\nexport function apply() {}\n',
  );
  writeFileSync(join(dir, "plugins.yml"), RUST_WRITES(["sleeping"]));
  const host = await startHost({ dir, builtins, watch: true });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.equal(globalThis[marker], undefined);
  assert.equal(host.status().find((plugin) => plugin.id === "sleeping")?.state, "disabled");
  assert.equal(host.status().find((plugin) => plugin.id === "awake")?.state, "running");
  await switchTo(host, dir, []);
  assert.equal(globalThis[marker], 1);
  assert.equal(host.status().find((plugin) => plugin.id === "sleeping")?.state, "running");
  delete globalThis[marker];
});
