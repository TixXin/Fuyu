import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { devLogFile } from "../src/host/dev-log.mjs";
import { DevPerf, locate } from "../src/host/perf.mjs";
import { SOURCE } from "../src/host/sources.mjs";
import { Usage } from "../src/host/usage.mjs";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup) await step();
});

function manifest(name) {
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugin",
    engines: { fuyu: ">=0.5.0" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "示例", en: "Example" },
      description: { "zh-CN": "示例插件", en: "An example plugin" },
      icon: "icon.png",
      categories: ["utilities"],
      host: "dist/host.js",
    },
  });
}

const BLOCK = `function block(ms) {\n  const end = performance.now() + ms;\n  while (performance.now() < end);\n}\n`;

function perfRecords(data, id) {
  const file = devLogFile(data, id);
  if (!existsSync(file)) return [];
  return readFileSync(file, "utf8")
    .replace(/\r\n/g, "\n")
    .split("\n")
    .filter(Boolean)
    .map((line) => JSON.parse(line))
    .filter((record) => record.kind === "perf");
}

test("a development plugin that blocks for 200 ms gets slow records naming the callback and where it was registered, plus its startup time", async () => {
  const sluggish = `${BLOCK}export const name = "sluggish";
export function apply(ctx) {
  block(200);
  ctx.on("probe/slow", () => block(200));
  ctx.on("probe/quick", () => block(1));
}
`;
  const made = workspace({
    "data/plugins.yml": `- id: "@ann/sluggish"\n  source: dev\n  path: ../sluggish\n- id: "@ann/heavy"\n  source: market\n`,
    "sluggish/package.json": manifest("@ann/sluggish"),
    "sluggish/dist/host.js": sluggish,
    "data/packages/@ann/heavy/package.json": manifest("@ann/heavy"),
    "data/packages/@ann/heavy/dist/host.js": `${BLOCK}export const name = "heavy";\nexport function apply() {\n  block(200);\n}\n`,
  });
  cleanup.push(made.remove);
  const data = join(made.dir, "data");
  const host = await startHost({ dir: data, watch: true });
  cleanup.push(() => host.stop());
  await host.settle();
  host.ctx.emit("probe/slow");
  host.ctx.emit("probe/quick");

  assert.ok(await until(() => perfRecords(data, "@ann/sluggish").filter((record) => record.type === "slow").length >= 2));
  const records = perfRecords(data, "@ann/sluggish");
  const slow = records.filter((record) => record.type === "slow");
  assert.deepEqual(
    slow.map(({ label, level, thresholdMs }) => [label, level, thresholdMs]),
    [
      ["apply", "warn", 50],
      ['ctx.on("probe/slow")', "warn", 50],
    ],
    "the 1 ms listener is not reported",
  );
  assert.ok(slow.every((record) => record.ms >= 200), JSON.stringify(slow));
  assert.equal(slow[0].where, "dist/host.js");
  const line = sluggish.split("\n").findIndex((text) => text.includes('ctx.on("probe/slow"')) + 1;
  assert.equal(slow[1].where, `dist/host.js:${line}:7`, "the listener points at the line that registered it");
  assert.match(slow[1].text, /^ctx\.on\("probe\/slow"\) blocked the plugin host for \d+(\.\d)? ms \(dist\/host\.js:\d+:7\)$/);

  const startup = records.find((record) => record.type === "startup");
  assert.ok(startup, "the startup time is logged");
  assert.ok(startup.applyMs >= 200 && startup.ms >= startup.applyMs + startup.importMs - 1, JSON.stringify(startup));
  assert.match(startup.text, /^started in [\d.]+ ms \(import [\d.]+ ms, (waiting for services [\d.]+ ms, )?apply [\d.]+ ms\)$/);

  assert.equal(existsSync(devLogFile(data, "@ann/heavy")), false, "an installed plugin's slow apply is not written anywhere");
});

test("a development plugin rebuilt while it waits for a service reports the new build's startup, not the old wait", async () => {
  const withInject = (inject) => {
    const pkg = JSON.parse(manifest("@ann/patient"));
    if (inject) pkg.fuyu.inject = { required: [inject] };
    return JSON.stringify(pkg);
  };
  const host = (inject) => `${inject ? `export const inject = ["${inject}"];\n` : ""}export const name = "patient";\nexport function apply() {}\n`;
  const made = workspace({
    "data/plugins.yml": `- id: "@ann/patient"\n  source: dev\n  path: ../patient\n`,
    "patient/package.json": withInject("ann.absent/v1"),
    "patient/dist/host.js": host("ann.absent/v1"),
  });
  cleanup.push(made.remove);
  const data = join(made.dir, "data");
  const started = await startHost({ dir: data, watch: true });
  cleanup.push(() => started.stop());
  await started.settle();
  const records = () => readFileSync(devLogFile(data, "@ann/patient"), "utf8").replace(/\r\n/g, "\n").split("\n").filter(Boolean).map((line) => JSON.parse(line));
  assert.ok(await until(() => existsSync(devLogFile(data, "@ann/patient")) && records().some((record) => record.kind === "status" && record.state === "waiting")));
  const waitedFrom = performance.now();
  assert.ok(await until(() => performance.now() - waitedFrom >= 500));

  const startup = () => records().find((record) => record.kind === "perf" && record.type === "startup");
  for (let round = 0; round < 16 && !startup(); round += 1) {
    made.write({ "patient/dist/host.js": host(null), "patient/package.json": withInject(null) });
    await until(() => Boolean(startup()), 500);
  }
  const record = startup();
  assert.ok(record, "the rebuilt plugin logged its startup");
  assert.ok(record.waitMs < 500, `the 500 ms the old build waited is not counted: ${JSON.stringify(record)}`);
});

function harness(entries) {
  const written = [];
  const histograms = [];
  const usage = { perf: null };
  const devLog = { entries: () => entries, write: (id, record) => written.push([id, record]) };
  const monitor = () => {
    const histogram = { max: 0, enabled: false, enable: () => (histogram.enabled = true), disable: () => (histogram.enabled = false), reset: () => (histogram.max = 0) };
    histograms.push(histogram);
    return histogram;
  };
  const perf = new DevPerf({ devLog, usage, monitor, tickMs: 60_000 });
  cleanup.push(() => perf.disarm());
  return { perf, usage, written, histograms, lag: (ms) => (histograms.at(-1).max = ms * 1e6) };
}

test("event loop lag is logged only when no slow callback of a development plugin explains it, and names what else was slow", () => {
  const entries = [{ options: { id: "@ann/dev", source: "dev" } }, { options: { id: "@ann/market", source: "market" } }];
  const { perf, usage, written, histograms, lag } = harness(entries);
  perf.arm();
  assert.equal(usage.perf, perf);
  assert.equal(histograms.length, 1);
  assert.equal(histograms[0].enabled, true);

  lag(40);
  perf.tick();
  assert.deepEqual(written, [], "a short delay is not lag");

  lag(230);
  perf.tick();
  assert.equal(written.length, 1);
  const [id, unexplained] = written.pop();
  assert.equal(id, "@ann/dev");
  assert.deepEqual([unexplained.type, unexplained.level, unexplained.ms, unexplained.suspects], ["lag", "warn", 230, []]);
  assert.match(unexplained.text, /outside a timed callback.*--inspect/);

  perf.slow("@ann/market", 220, { label: 'ctx.on("x")', where: null });
  lag(230);
  perf.tick();
  const [, blamed] = written.pop();
  assert.deepEqual(blamed.suspects, [{ plugin: "@ann/market", label: 'ctx.on("x")', ms: 220 }]);
  assert.match(blamed.text, /slow at that moment: @ann\/market ctx\.on\("x"\) 220 ms/);

  perf.slow("@ann/dev", 220, { label: "ctx.setInterval()", where: "dist/host.js:3:7" });
  assert.equal(written.pop()[1].type, "slow");
  lag(230);
  perf.tick();
  assert.deepEqual(written, [], "the slow record already explains this lag");

  entries.splice(0, 1);
  perf.tick();
  assert.equal(usage.perf, null, "no development plugin left: monitoring stops");
  assert.equal(histograms[0].enabled, false);
});

test("a host with no development plugin never starts the monitors, and the threshold comes from the dev entry", () => {
  const none = harness([{ options: { id: "@ann/market", source: "market" } }]);
  none.perf.arm();
  assert.equal(none.usage.perf, null);
  assert.equal(none.histograms.length, 0);

  const tuned = harness([{ options: { id: "@ann/dev", source: "dev", slowMs: 300 } }]);
  tuned.perf.arm();
  tuned.perf.slow("@ann/dev", 250, { label: "apply", where: null });
  assert.deepEqual(tuned.written, [], "250 ms is under the 300 ms this plugin asked for");
  tuned.perf.slow("@ann/dev", 320, { label: "apply", where: null });
  assert.equal(tuned.written.at(-1)[1].thresholdMs, 300);
});

test("a stack frame is reported relative to the plugin folder, without the version query", () => {
  const root = join(made().dir, "build", "package");
  const url = `${pathToFileURL(join(root, "dist", "host.js")).href}?fuyu-v=1.0.0-abc`;
  const stack = ["Error", "    at DevPerf.where (file:///somewhere/perf.mjs:1:1)", `    at apply (${url}:12:7)`].join("\n");
  assert.equal(locate(stack, root), "dist/host.js:12:7");
  assert.equal(locate(stack, join(root, "other")), null);
  const entry = { options: { id: "@ann/dev", source: "dev", [SOURCE]: { root } } };
  const { perf } = harness([entry]);
  perf.arm();
  assert.equal(perf.where("@ann/market"), null, "only development plugins pay for a stack");
});

test("dev perf stack capture is lazy and excluded from the enclosing apply frame's own time", () => {
  const usage = new Usage();
  const slowCalls = [];
  let resolves = 0;
  usage.perf = {
    floorMs: 50,
    captureWhere() {
      const end = performance.now() + 70;
      while (performance.now() < end);
      return () => {
        resolves += 1;
        return "dist/host.js:4:3";
      };
    },
    slow(id, took, site) {
      slowCalls.push([id, took, site]);
    },
  };
  let wrapped;
  usage.time("@ann/dev", () => {
    wrapped = usage.wrap("@ann/dev", () => {}, 'ctx.on("x")');
  }, null, [], { label: "apply", where: null });
  assert.deepEqual(slowCalls, [], "stack capture overhead during apply is not reported as a slow apply");
  assert.equal(resolves, 0, "the registration stack is not formatted until a slow record is actually written");
  assert.ok((usage.cpu.get("@ann/dev")?.cpuMs ?? 0) < 50);

  const entry = { options: { id: "@ann/dev", source: "dev", [SOURCE]: { root: made().dir } } };
  const { perf, written } = harness([entry]);
  perf.arm();
  const site = { label: 'ctx.on("x")', where: () => { resolves += 1; return "dist/host.js:4:3"; } };
  perf.slow("@ann/dev", 80, site);
  perf.slow("@ann/dev", 90, site);
  assert.equal(resolves, 1, "the lazy stack resolver runs once and caches its string");
  assert.equal(written.length, 2);
  assert.equal(written[0][1].where, "dist/host.js:4:3");
  assert.equal(written[1][1].where, "dist/host.js:4:3");
  assert.equal(typeof wrapped, "function");
});

function made() {
  const space = workspace({ "build/package/.keep": "" });
  cleanup.push(space.remove);
  return space;
}
