import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { EXTENSION_POINTS } from "@fuyu/plugin-base/protocol";
import { SOURCE } from "../src/host/sources-key.mjs";
import { TIER, withTier } from "../src/host/tiers.mjs";
import { eventually, launch, window as openWindow } from "./peer-harness.mjs";
import { sleep, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.splice(0).reverse()) await step();
});

const SEAM = "search.sources";
const BOARD = {
  "app/builtins.json": JSON.stringify({ format: 1, plugins: [{ id: "board", kind: "builtin", root: "board", host: "index.mjs" }] }),
  "app/board/index.mjs": `import { defineService } from "@fuyu/plugin-base/services";
import { defineBuiltinSeam } from ${JSON.stringify(new URL("../src/app/builtinSeam.mjs", import.meta.url).href)};
const boardV1 = defineService("board/v1", { methods: { names: true }, events: {} });
export function apply(ctx) {
  const seam = defineBuiltinSeam(ctx, {
    point: "search.sources/v1",
    legacySeam: ${JSON.stringify(SEAM)},
    accessor: "searchSources",
    service: "board/v1",
    toContribution: (spec) => ({
      id: spec.id,
      order: spec.order ?? 100,
      data: { id: spec.id, label: spec.label, hasSearch: true },
      handler: () => [],
    }),
  });
  ctx.services.provide(boardV1, { names: () => seam.list().map((entry) => entry.data?.id ?? entry.id).sort() });
}
`,
};

const manifest = (id, version, app = {}) => {
  const scope = id.split("/")[0].slice(1);
  const owner = scope === "fuyu" ? "TixXin" : scope;
  return JSON.stringify({
    name: id, version, type: "module", license: "MIT", repository: `github:${owner}/plugins`, engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": id, en: id }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs", ...app },
  });
};

const PLAIN = { app: {}, use: "" };
const USE = `ctx.inject([${JSON.stringify(SEAM)}], (inner) => { inner.searchSources.register({ id: tag, label: { "zh-CN": tag, en: tag }, search: () => [] }); });`;
const DECLARED = { app: { inject: { optional: [SEAM] } }, use: USE };
const UNDECLARED = { app: {}, use: USE };

function pkg(id, version, { app, use, timers = true }) {
  const root = `data/packages/${id}`;
  return {
    [`${root}/package.json`]: manifest(id, version, app),
    [`${root}/icon.svg`]: "<svg/>",
    [`${root}/host.mjs`]: `import { appendFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { isMainThread } from "node:worker_threads";
const tag = ${JSON.stringify(`${id}@${version}`)};
const where = isMainThread ? "main" : "worker";
export function apply(ctx) {
  mkdirSync(ctx.dataDir, { recursive: true });
  const note = (what) => appendFileSync(join(ctx.dataDir, "life.log"), [what, tag, where].join(" ") + "\\n");
  note("start");
  ${timers ? 'ctx.setInterval(() => note("tick"), 15);' : ""}
  ctx.effect(() => async () => {
    await new Promise((resolve) => setTimeout(resolve, 150));
    note("stop");
  });
  ${use}
}
`,
  };
}

const listing = (ids, extra = "") => ids.map((id) => `- id: "${id}"\n  source: market\n`).join("") + extra;

function lifeOf(dir, id) {
  const file = join(dir, "data", "data", ...id.split("/"), "life.log");
  return existsSync(file) ? readFileSync(file, "utf8").trim().split("\n").map((line) => line.split(" ")) : [];
}

const startsOf = (dir, id) => lifeOf(dir, id).filter(([what]) => what === "start").map(([, tag, where]) => `${tag.split("@").at(-1)} ${where}`);

function assertOneAtATime(dir, id) {
  let running = null;
  for (const [what, tag, where] of lifeOf(dir, id)) {
    const copy = `${tag} ${where}`;
    if (what === "start") running = copy;
    assert.equal(copy, running, `${copy} was still at work (${what}) after ${running} had started`);
  }
}

async function start(files, options = {}) {
  const space = workspace({ ...BOARD, ...files });
  cleanup.push(space.remove);
  const host = await startHost({ dir: join(space.dir, "data"), builtins: join(space.dir, "app"), tier: "main", memorySampling: false, appVersion: "0.6.0", ...options });
  cleanup.push(() => host.stop());
  await host.settle();
  const status = (id) => host.status().find((item) => item.id === id);
  const names = () => host.serviceHub.invoke("board/v1", "names", {}, {});
  return { space, host, status, names };
}

test("an official allowlisted plugin switching isolation between worker and main stops the old copy before starting the new one", async () => {
  const id = "@fuyu/shift";
  const { space, host, status, names } = await start(
    {
      ...pkg(id, "1.0.0", { app: { isolation: "worker" }, use: "" }),
      "data/plugins.yml": `- id: "${id}"\n  source: market\n  official: true\n`,
    },
    { mainHostOfficialAllowlist: [id] },
  );
  const upgrade = async (version, kind, where) => {
    space.write(pkg(id, version, kind));
    await host.reapplyConfig();
    await eventually(() => startsOf(space.dir, id).at(-1) === `${version} ${where}`, `${version} to start in ${where}`);
    await eventually(() => status(id).state === "running", `${version} to report running`);
    await sleep(250);
  };
  await eventually(() => status(id).state === "running", "1.0.0 to run");
  await upgrade("2.0.0", DECLARED, "main");
  assert.deepEqual(await names(), [`${id}@2.0.0`]);
  await upgrade("3.0.0", { ...DECLARED, app: { ...DECLARED.app, isolation: "worker" } }, "worker");
  await eventually(async () => (await names()).includes(`${id}@3.0.0`), "3.0.0 seam bridged from worker");
  await upgrade("4.0.0", { app: { isolation: "worker" }, use: "" }, "worker");
  assert.deepEqual(await names(), []);
  assert.deepEqual(startsOf(space.dir, id), ["1.0.0 worker", "2.0.0 main", "3.0.0 worker", "4.0.0 worker"]);
  assertOneAtATime(space.dir, id);
  await host.stop();
});

test("declared and undeclared legacy seam users stay in the worker pool and register across the thread boundary", async () => {
  const { space, host, status, names } = await start({
    ...pkg("@ann/listed", "1.0.0", DECLARED),
    ...pkg("@ann/quiet", "1.0.0", UNDECLARED),
    ...pkg("@ann/mate", "1.0.0", PLAIN),
    "data/plugins.yml": listing(["@ann/listed", "@ann/quiet", "@ann/mate"]),
  });
  await eventually(async () => {
    const list = await names();
    return list.includes("@ann/listed@1.0.0") && list.includes("@ann/quiet@1.0.0");
  }, "both seam contributions to reach the built-in");
  await eventually(() => ["@ann/listed", "@ann/quiet", "@ann/mate"].every((id) => status(id).state === "running"), "all three to run");
  assert.equal(status("@ann/listed").tier, "worker");
  assert.equal(status("@ann/quiet").tier, "worker");
  assert.equal(status("@ann/mate").tier, "worker");
  space.write(pkg("@ann/quiet", "1.1.0", UNDECLARED));
  await host.reapplyConfig();
  await eventually(async () => (await names()).includes("@ann/quiet@1.1.0"), "the upgrade to register");
  assert.deepEqual(startsOf(space.dir, "@ann/quiet"), ["1.0.0 worker", "1.1.0 worker"]);
  assertOneAtATime(space.dir, "@ann/quiet");
});

test("seam-using plugins in the worker pool still sleep when idle and wake in worker on the next call to the service they extend", async () => {
  const sleepy = { activation: ["extends:board/v1"], idleUnload: "5m" };
  let nowMs = 1_000_000;
  const { space, host, status, names } = await start(
    {
      ...pkg("@ann/listed", "1.0.0", { ...DECLARED, app: { ...DECLARED.app, ...sleepy }, timers: false }),
      ...pkg("@ann/quiet", "1.0.0", { ...UNDECLARED, app: sleepy, timers: false }),
      "data/plugins.yml": listing(["@ann/listed", "@ann/quiet"]),
    },
    { now: () => nowMs, idleCheckMs: 3_600_000 },
  );
  const ids = ["@ann/listed", "@ann/quiet"];
  const tags = ids.map((id) => `${id}@1.0.0`);
  assert.deepEqual(ids.map((id) => status(id).state), ["dormant", "dormant"]);
  assert.deepEqual((await names()).sort(), tags, "the first call wakes both in worker and sees their seam contributions");
  for (let round = 0; round < 2; round += 1) {
    nowMs += 360_000;
    host.unloading.check();
    await host.settle();
    await eventually(() => ids.every((id) => status(id).state === "dormant" && lifeOf(space.dir, id).at(-1)[0] === "stop"), "both to be unloaded");
    assert.deepEqual((await names()).sort(), tags);
  }
  assert.deepEqual(startsOf(space.dir, "@ann/listed"), ["1.0.0 worker", "1.0.0 worker", "1.0.0 worker"]);
  assert.deepEqual(startsOf(space.dir, "@ann/quiet"), ["1.0.0 worker", "1.0.0 worker", "1.0.0 worker"]);
  for (const id of ids) assertOneAtATime(space.dir, id);
});

test("installing, upgrading and turning off a worker plugin takes effect without any other event", async () => {
  const { space, host, status } = await start({ ...pkg("@ann/first", "1.0.0", PLAIN), "data/plugins.yml": listing(["@ann/first"]) });
  await eventually(() => status("@ann/first").state === "running", "the first plugin to run");
  space.write({ ...pkg("@ann/second", "1.0.0", PLAIN), "data/plugins.yml": listing(["@ann/first", "@ann/second"]) });
  await host.reapplyConfig();
  await eventually(() => status("@ann/second").state === "running", "the installed plugin to run");
  space.write({ "data/plugins.yml": listing(["@ann/second"], '- id: "@ann/first"\n  source: market\n  disabled: true\n') });
  await host.reapplyConfig();
  await eventually(() => lifeOf(space.dir, "@ann/first").at(-1)?.[0] === "stop", "the plugin that was turned off to stop");
  assert.equal(status("@ann/first").state, "disabled");
});

test("declaring a seam never brings any third-party, official, restricted or process plugin into the main host", async () => {
  const meta = { host: "host.mjs", inject: { required: [SEAM], optional: [] } };
  const tierOf = (options) => withTier([{ id: "@ann/x", name: "x", ...options, [SOURCE]: { ...meta, ...options.meta } }], "main")[0][TIER];
  assert.equal(tierOf({ source: "manual" }), "restricted");
  assert.equal(tierOf({ source: "market", unreviewed: true }), "restricted");
  assert.equal(tierOf({ source: "market", meta: { isolation: "process" } }), "process");
  assert.equal(tierOf({ source: "manual", trusted: true, meta: { isolation: "process" } }), "process");
  assert.equal(tierOf({ source: "market" }), "worker");
  assert.equal(tierOf({ source: "manual", trusted: true }), "worker");
  assert.equal(tierOf({ source: "market", meta: { inject: { required: ["search/v1", "commands"], optional: [] } } }), "worker");
  for (const seam of EXTENSION_POINTS) assert.equal(tierOf({ source: "market", meta: { inject: { required: [], optional: [seam] } } }), "worker", seam);

  const { space, host, status, names } = await start({
    ...pkg("@ann/hand", "1.0.0", DECLARED),
    ...pkg("@ann/new", "1.0.0", DECLARED),
    ...pkg("@ann/plain", "1.0.0", PLAIN),
    ...pkg("@ann/heavy", "1.0.0", { ...DECLARED, app: { ...DECLARED.app, isolation: "process" } }),
    "data/plugins.yml": '- id: "@ann/hand"\n  source: manual\n- id: "@ann/new"\n  source: market\n  unreviewed: true\n- id: "@ann/heavy"\n  source: market\n- id: "@ann/plain"\n  source: market\n',
  });
  for (const id of ["@ann/hand", "@ann/new", "@ann/heavy"]) host.ctx.emit("plugin-base/gate", id);
  host.workerPool.handleWorkerNotify({ assigned: new Set(["@ann/hand", "@ann/heavy"]) }, "worker.seams", { plugin: "@ann/hand", seams: [SEAM] });
  host.workerPool.handleWorkerNotify({ assigned: new Set(["@ann/hand", "@ann/heavy"]) }, "worker.seams", { plugin: "@ann/heavy", seams: [SEAM] });
  host.workerPool.handleWorkerNotify({ assigned: new Set(["@ann/plain"]) }, "worker.seams", { plugin: "@ann/plain", seams: [SEAM] });
  await host.settle();
  await sleep(300);
  assert.equal(status("@ann/plain").tier, "worker", "forged worker.seams report never moves a plugin to main host");
  assert.deepEqual(["@ann/hand", "@ann/new", "@ann/heavy"].map((id) => status(id).tier), ["restricted", "restricted", "process"]);
  assert.deepEqual(await names(), []);
  for (const id of ["@ann/hand", "@ann/new", "@ann/heavy"]) assert.deepEqual(startsOf(space.dir, id), []);
});

test("a restricted plugin that reaches for a seam keeps running and says what it waits for", async () => {
  const space = workspace({
    ...BOARD,
    "data/packages/@ann/hand/package.json": manifest("@ann/hand", "1.0.0", DECLARED.app),
    "data/packages/@ann/hand/icon.svg": "<svg/>",
    "data/packages/@ann/hand/host.mjs": `const tag = "@ann/hand";\nexport function apply(ctx) {\n  ${USE}\n}\n`,
    "data/plugins.yml": '- id: "@ann/hand"\n  source: manual\n',
  });
  cleanup.push(space.remove);
  const dir = join(space.dir, "data");
  const main = launch(dir, ["--tier", "main", "--builtins", join(space.dir, "app")]);
  const mainUp = await main.next((message) => message.method === "ready" || message.method === "fatal");
  assert.equal(mainUp.method, "ready", JSON.stringify(mainUp));
  const { port, token } = mainUp.params.windows;
  const call = await openWindow(port, token);
  const issued = await main.call("peer.issue", { plugin: "@ann/hand" });
  const restricted = launch(dir, ["--tier", "restricted", "--plugin", "@ann/hand", "--peer-port", String(issued.port), "--peer-token", issued.token]);
  const up = await restricted.next((message) => message.method === "ready" || message.method === "fatal");
  assert.equal(up.method, "ready", JSON.stringify(up));
  const hand = (await call("status")).find((item) => item.id === "@ann/hand");
  assert.deepEqual([hand.state, hand.tier, hand.waitingFor], ["running", "restricted", [SEAM]]);
  assert.deepEqual((await call("diag", { plugin: "@ann/hand" })).problems.map(({ code, service }) => [code, service]), [["seam-out-of-reach", SEAM]]);
  assert.deepEqual(await call("service.call", { service: "board/v1", method: "names", params: {} }), []);
});
