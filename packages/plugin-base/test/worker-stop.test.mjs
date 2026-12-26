import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { WORKER_STOP_WAIT_MS } from "../src/host/worker-pool.mjs";
import { cleanup } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const OFFICIAL = "@fuyu/keeps";
const THIRD = "@ann/keeps";

const manifest = (id) =>
  JSON.stringify({
    name: id,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${id.startsWith("@fuyu/") ? "TixXin" : "ann"}/plugins`,
    engines: { fuyu: ">=0.3.18" },
    fuyu: { manifest: 1, displayName: { "zh-CN": id, en: id }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs" },
  });

const savesOnStop = (rest = "") => `import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
export function apply(ctx) {
  const { dataDir } = ctx;
  ctx.effect(() => () => {
    mkdirSync(dataDir, { recursive: true });
    writeFileSync(join(dataDir, "last.txt"), "saved");
    ${rest}
  });
}
`;

async function started(plugins) {
  const files = { "plugins.yml": config(plugins.map(({ id }) => ({ id: `"${id}"`, name: "./host.mjs", extra: `  source: market\n${id.startsWith("@fuyu/") ? "  official: true\n" : ""}` }))) };
  for (const { id, host } of plugins) {
    files[`packages/${id}/package.json`] = manifest(id);
    files[`packages/${id}/icon.svg`] = "<svg/>";
    files[`packages/${id}/host.mjs`] = host;
  }
  const space = workspace(files);
  cleanup.push(space.remove);
  const host = await startHost({ dir: space.dir, tier: "main", memorySampling: false });
  await host.settle();
  for (const { id } of plugins) assert.equal(host.status().find((item) => item.id === id)?.state, "running", id);
  const saved = (id) => {
    const file = join(space.dir, "data", ...id.split("/"), "last.txt");
    return existsSync(file) && readFileSync(file, "utf8");
  };
  return { host, saved };
}

test("plugins in both worker domains get to save when Fuyu closes, without waiting for the time limit", async () => {
  const { host, saved } = await started([OFFICIAL, THIRD].map((id) => ({ id, host: savesOnStop() })));
  const at = performance.now();
  await host.stop();
  assert.ok(performance.now() - at < WORKER_STOP_WAIT_MS, "a worker that is done is not waited for");
  assert.deepEqual([OFFICIAL, THIRD].map(saved), ["saved", "saved"]);
});

test("a worker that never finishes stopping is ended after the time limit", async () => {
  const { host, saved } = await started([{ id: OFFICIAL, host: savesOnStop("while (true);") }]);
  const at = performance.now();
  await host.stop();
  const took = performance.now() - at;
  assert.ok(took >= WORKER_STOP_WAIT_MS - 50 && took < 2 * WORKER_STOP_WAIT_MS, `took ${took} ms`);
  assert.equal(saved(OFFICIAL), "saved");
});
