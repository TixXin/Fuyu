import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { devLogFile } from "../src/host/dev-log.mjs";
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
    fuyu: { manifest: 1, displayName: { "zh-CN": "示例", en: "Example" }, description: { "zh-CN": "示例插件", en: "An example plugin" }, icon: "icon.png", categories: ["utilities"], host: "dist/host.js" },
  });
}

const HOST = `export const name = "chatty";
export function apply(ctx) {
  globalThis.devToolsProbe = (globalThis.devToolsProbe ?? 0) + 1;
  ctx.on("probe/boom", () => {
    throw new Error("boom in a listener");
  });
}
`;

async function open() {
  const made = workspace({
    "data/plugins.yml": `- id: "@ann/chatty"\n  source: dev\n  path: ../chatty\n- id: "@ann/weather"\n  source: market\n`,
    "chatty/package.json": manifest("@ann/chatty"),
    "chatty/dist/host.js": HOST,
    "data/packages/@ann/weather/package.json": manifest("@ann/weather"),
    "data/packages/@ann/weather/dist/host.js": `export const name = "weather";\nexport function apply() {}\n`,
  });
  cleanup.push(made.remove);
  const data = join(made.dir, "data");
  const host = await startHost({ dir: data, watch: true });
  cleanup.push(() => host.stop());
  await host.settle();
  return { host, data };
}

const devStatus = (host, id) => host.status().find((entry) => entry.id === id)?.devLog;

test("a development plugin's new errors show in its status until its log is read, and the log can be cleared", async () => {
  const { host, data } = await open();
  assert.deepEqual(devStatus(host, "@ann/chatty"), { unseenErrors: 0, lastErrorAt: null });
  assert.equal(devStatus(host, "@ann/weather"), undefined, "installed plugins carry no development log state");

  host.ctx.emit("probe/boom");
  assert.ok(await until(() => devStatus(host, "@ann/chatty")?.unseenErrors === 1));
  assert.equal(typeof devStatus(host, "@ann/chatty").lastErrorAt, "number");

  const read = host.devLog.recent("@ann/chatty");
  assert.equal(read.file, devLogFile(data, "@ann/chatty"));
  assert.ok(read.records.some((record) => record.kind === "error" && /boom in a listener/.test(record.text)));
  assert.equal(devStatus(host, "@ann/chatty").unseenErrors, 0, "reading the log marks its errors as seen");
  assert.equal(host.devLog.recent("@ann/weather"), null);

  assert.equal(host.devLog.clear("@ann/chatty"), true);
  assert.equal(existsSync(devLogFile(data, "@ann/chatty")), false);
  assert.deepEqual(host.devLog.recent("@ann/chatty").records, []);
  assert.equal(host.devLog.clear("@ann/weather"), false);
});

test("reloading a development plugin loads it again without a rebuild; other plugins cannot be reloaded this way", async () => {
  const { host } = await open();
  const before = globalThis.devToolsProbe;
  assert.ok(host.reloadDev("@ann/chatty") > 0);
  assert.ok(await until(() => globalThis.devToolsProbe > before, 8000), "the plugin applied again");
  assert.ok(await until(() => host.devLog.recent("@ann/chatty").records.some((record) => record.kind === "reload")));
  assert.equal(host.reloadDev("@ann/weather"), 0);
  assert.equal(host.reloadDev("@ann/nobody"), 0);
});
