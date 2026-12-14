import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { until, workspace } from "./workspace.mjs";

const { catalog, cases } = JSON.parse(readFileSync(new URL("./fixtures/switch-recovery.json", import.meta.url), "utf8"));
const CATALOG = { format: 1, plugins: catalog.map((plugin) => ({ ...plugin, root: plugin.id, host: "index.mjs" })) };
const MODULES = Object.fromEntries(
  catalog.map(({ id }) => [`app/${id}/index.mjs`, `export const name = ${JSON.stringify(id)};\nexport const apply = (_ctx, config) => void ((globalThis.switchProbe ??= {})[${JSON.stringify(id)}] = { ...config });\n`]),
);

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

async function open(text, { known, rpc, watch = false } = {}) {
  globalThis.switchProbe = {};
  const made = workspace({
    "app/builtins.json": JSON.stringify(CATALOG),
    ...MODULES,
    "data/plugins.yml": text,
    ...(known ? { "data/builtin-switches.json": JSON.stringify({ version: 1, plugins: known }) } : {}),
  });
  cleanup.push(made.remove);
  const host = await startHost({ dir: join(made.dir, "data"), builtins: join(made.dir, "app"), watch, ...(rpc ? { rpc } : {}) });
  cleanup.push(() => host.stop());
  await host.settle();
  return { host, made };
}

const running = (host) => Object.fromEntries(host.status().filter((plugin) => catalog.some(({ id }) => id === plugin.id)).map((plugin) => [plugin.id, plugin.state === "running"]));

function kernel(answer) {
  const reports = [];
  return {
    reports,
    handle() {},
    notify() {},
    call: async (method, params) => {
      if (method !== "builtins.follow") throw Object.assign(new Error(method), { code: "no-method" });
      reports.push(params);
      return answer(params);
    },
  };
}

for (const { name, text, known, expect } of cases) {
  test(`the host settles like the kernel: ${name}`, async () => {
    const { host } = await open(text, { known });
    assert.deepEqual(running(host), Object.fromEntries(Object.entries(expect).map(([id, { enabled }]) => [id, enabled])));
    for (const [id, { enabled, config }] of Object.entries(expect)) if (enabled) assert.deepEqual(globalThis.switchProbe[id], config, id);
  });
}

test("the kernel hears what the file says and has the last word while it is broken", async () => {
  let ruling = null;
  const rpc = kernel(({ intact }) => (intact ? { stale: false, switches: {} } : ruling));
  ruling = { stale: false, switches: Object.fromEntries(catalog.map(({ id }) => [id, { enabled: id !== "timer", config: {} }])) };
  const broken = "- id: clipboard\n  disabled: true\n  config:\n    nested: [1]\n    size: 3\n- id: timer\n  config: [unclosed\n";
  const { host, made } = await open(broken, { rpc, watch: true });
  assert.deepEqual(rpc.reports[0], {
    content: broken,
    intact: false,
    certain: true,
    found: { clipboard: { enabled: false, config: { size: 3 } }, timer: { enabled: null, config: null } },
  });
  assert.ok(await until(() => running(host).clipboard && !running(host).timer));

  const fixed = "- id: clipboard\n  disabled: true\n";
  made.write({ "data/plugins.yml": fixed });
  assert.ok(await until(() => !running(host).clipboard && running(host).timer));
  assert.equal(host.info().configError, null);
  assert.deepEqual(rpc.reports.at(-1), { content: fixed, intact: true, certain: true, found: { clipboard: { enabled: false, config: {} } } });
});

test("a file that breaks while the host runs keeps the switches it had", async () => {
  const { host, made } = await open("- id: clipboard\n  disabled: true\n- id: timer\n  config:\n    label: mine\n", { watch: true });
  made.write({ "data/plugins.yml": "foo: [unclosed\n" });
  assert.ok(await until(() => host.info().configError?.kind === "corrupt"));
  await host.settle();
  assert.deepEqual(running(host), { clipboard: false, timer: true, music: true, ask: true, core: true });
});
