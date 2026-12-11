import assert from "node:assert/strict";
import { existsSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { after, test } from "node:test";
import { readPackage } from "@fuyu/plugin-manifest";
import { startHost } from "@fuyu/plugin-base/host";
import { build, dev, devLogFile, pack, readDevLog } from "../src/index.mjs";
import { copyFixture, tempDir, writeFiles } from "./helpers.mjs";

const MAP_COMMENT = "//# sourceMappingURL=data:application/json;base64,";

const HOST = `import { defineService } from "@fuyu/plugin-base/services";

const weather = defineService("ann.weather/v1", { methods: { now: true }, events: { changed: true } });

function block(ms: number) {
  const end = performance.now() + ms;
  while (performance.now() < end);
}

export const name = "hello";
export const inject = ["clients"];

export function apply(ctx: any) {
  const forecast = ctx.services.get(weather);
  forecast.on("changed", () => block(120));
}
`;

const stops = [];
after(async () => {
  for (const stop of stops) await stop();
});

async function until(check, ms = 8000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    const value = check();
    if (value) return value;
    await new Promise((done) => setTimeout(done, 50));
  }
  return check();
}

test("a slow service listener in a plugin under fuyu-plugin dev is named by service and event and points at its source line", async () => {
  const data = join(tempDir("source-map"), "data");
  writeFiles(data, { "plugins.yml": "[]\n" });
  const dir = copyFixture("hello", (plugin) => writeFileSync(join(plugin, "src", "host.ts"), HOST));
  const session = await dev(dir, { dataDir: data, once: true });
  assert.ok(readFileSync(join(session.result.outDir, "dist", "host.js"), "utf8").includes(MAP_COMMENT), "the dev build carries an inline source map");

  const host = await startHost({ dir: data, appVersion: "0.6.0", watch: true });
  stops.push(() => host.stop());
  await host.settle();
  const records = () => readDevLog(devLogFile(data, "@someone/fuyu-hello"));
  assert.ok(await until(() => records().some((record) => record.kind === "status" && record.state === "running")), JSON.stringify(records()));
  host.ctx.emit("service:ann.weather/v1:changed", { temp: 30 });

  const slow = await until(() => records().find((record) => record.kind === "perf" && record.type === "slow"));
  assert.ok(slow, JSON.stringify(records()));
  assert.equal(slow.label, 'ann.weather/v1.on("changed")');
  const line = HOST.split("\n").findIndex((text) => text.includes('forecast.on("changed"')) + 1;
  assert.match(slow.where, new RegExp(`^src/host\\.ts:${line}:\\d+$`));
  assert.ok(slow.text.endsWith(`(${slow.where})`), slow.text);
});

test("the dev inline source map resolves back to the real src/host.ts file on disk", async () => {
  const data = join(tempDir("source-map-paths"), "data");
  writeFiles(data, { "plugins.yml": "[]\n" });
  const dir = copyFixture("hello", (plugin) => writeFileSync(join(plugin, "src", "host.ts"), HOST));
  const session = await dev(dir, { dataDir: data, once: true });
  const builtFile = join(session.result.outDir, "dist", "host.js");
  const text = readFileSync(builtFile, "utf8");
  const at = text.lastIndexOf(MAP_COMMENT);
  assert.ok(at >= 0, "expected inline source map comment");
  const map = JSON.parse(Buffer.from(text.slice(at + MAP_COMMENT.length).trim(), "base64").toString("utf8"));
  const hostEntry = map.sources.find((source) => source.endsWith("src/host.ts"));
  assert.ok(hostEntry, `expected a src/host.ts entry in ${JSON.stringify(map.sources)}`);
  const resolved = resolve(dirname(builtFile), hostEntry);
  assert.equal(existsSync(resolved), true, `source map entry ${hostEntry} resolved to missing ${resolved}`);
  assert.equal(realpathSync(resolved), realpathSync(join(dir, "src", "host.ts")));
});

test("build and pack leave the source map out, even when asked for one", async () => {
  const dir = copyFixture();
  const built = await build(dir, { outDir: tempDir("plain") });
  assert.ok(!readFileSync(join(built.outDir, "dist", "host.js"), "utf8").includes("sourceMappingURL"));
  const packed = await pack(dir, { sourceMap: true, outDir: tempDir("packed"), file: join(tempDir("fuyu"), "hello.fuyu") });
  const host = readPackage(readFileSync(packed.file)).files.find((file) => file.path === "dist/host.js");
  assert.ok(host && !host.data.toString("utf8").includes("sourceMappingURL"));
});
