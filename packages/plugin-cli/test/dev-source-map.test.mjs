import assert from "node:assert/strict";
import { copyFileSync, existsSync, mkdirSync, readFileSync, realpathSync, rmSync, statSync, utimesSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { after, test } from "node:test";
import { readPackage } from "@fuyu/plugin-manifest";
import { startHost } from "@fuyu/plugin-base/host";
import { build, dev, devLogFile, pack, readDevLog } from "../src/index.mjs";
import { snapshotPluginSources } from "../src/dev.mjs";
import { copyFixture, editJson, tempDir, writeFiles } from "./helpers.mjs";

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

function waitForRecords(host, pluginId, read, predicate) {
  return new Promise((resolve, reject) => {
    let off = () => {};
    let timer = null;
    const stop = () => {
      off();
      clearInterval(timer);
    };
    const inspect = () => {
      const entry = host.status().find((item) => item.id === pluginId);
      if (entry?.state === "failed") {
        stop();
        reject(new Error(entry.error ?? `plugin ${pluginId} failed`));
        return;
      }
      const value = predicate(read());
      if (value) {
        stop();
        resolve(value);
      }
    };
    off = host.watchStatus(() => inspect());
    timer = setInterval(inspect, 50);
    timer.unref?.();
    inspect();
  });
}

function createDevSignals() {
  const rebuilt = [];
  const renamed = [];
  const errors = [];
  const waiters = new Set();
  const notify = () => {
    for (const check of [...waiters]) check();
  };
  return {
    rebuilt,
    renamed,
    errors,
    options: {
      onError: (error) => {
        errors.push(String(error?.stack ?? error));
        notify();
      },
      onRebuild: (res) => {
        rebuilt.push(res);
        notify();
      },
      onRename: (info) => {
        renamed.push(info);
        notify();
      },
    },
    waitFor(predicate) {
      return new Promise((resolve, reject) => {
        const inspect = () => {
          if (errors.length > 0) {
            waiters.delete(inspect);
            reject(new Error(`dev rebuild error: ${errors.join(" | ")}`));
            return;
          }
          const value = predicate();
          if (value) {
            waiters.delete(inspect);
            resolve(value);
          }
        };
        waiters.add(inspect);
        inspect();
      });
    },
  };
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
  await waitForRecords(
    host,
    "@someone/fuyu-hello",
    records,
    (all) => all.some((record) => record.kind === "status" && record.state === "running") && all.some((record) => record.kind === "perf" && record.type === "startup"),
  );
  const before = records().length;
  host.ctx.emit("service:ann.weather/v1:changed", { temp: 30 });

  const slow = await waitForRecords(host, "@someone/fuyu-hello", records, (all) => all.slice(before).find((record) => record.kind === "perf" && record.type === "slow"));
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
  const dir = copyFixture("hello", (plugin) => {
    const island = readFileSync(join(plugin, "src", "island.tsx"), "utf8");
    writeFileSync(join(plugin, "src", "island.tsx"), island.replace('data-plugin="hello"', 'data-plugin="hello" data-env={process.env.NODE_ENV}'));
  });
  const built = await build(dir, { outDir: tempDir("plain") });
  assert.ok(!readFileSync(join(built.outDir, "dist", "host.js"), "utf8").includes("sourceMappingURL"));
  const builtClient = readFileSync(join(built.outDir, "dist", "island.js"), "utf8");
  assert.ok(!builtClient.includes("sourceMappingURL"));
  assert.match(builtClient, /"data-env":\s*"production"/);
  assert.equal(existsSync(join(built.outDir, "dist", "island.css")), false);
  const packed = await pack(dir, { sourceMap: true, outDir: tempDir("packed"), file: join(tempDir("fuyu"), "hello.fuyu") });
  const files = readPackage(readFileSync(packed.file)).files;
  const host = files.find((file) => file.path === "dist/host.js");
  const client = files.find((file) => file.path === "dist/island.js");
  assert.ok(host && !host.data.toString("utf8").includes("sourceMappingURL"));
  assert.ok(client && !client.data.toString("utf8").includes("sourceMappingURL"));
  assert.match(client.data.toString("utf8"), /"data-env":\s*"production"/);
  assert.equal(files.some((file) => file.path === "dist/island.css"), false);
});

test("dev builds client bundles with inline sourcemaps, NODE_ENV=development, companion CSS and incremental writes", async () => {
  const data = join(tempDir("client-dev-map"), "data");
  writeFiles(data, { "plugins.yml": "[]\n" });
  const dir = copyFixture("hello", (plugin) => {
    const island = readFileSync(join(plugin, "src", "island.tsx"), "utf8");
    writeFileSync(join(plugin, "src", "island.tsx"), island.replace('data-plugin="hello"', 'data-plugin="hello" data-env={process.env.NODE_ENV}'));
  });
  const session = await dev(dir, { dataDir: data, once: true });
  const clientFile = join(session.result.outDir, "dist", "island.js");
  const hostFile = join(session.result.outDir, "dist", "host.js");
  const cssFile = join(session.result.outDir, "dist", "island.css");
  const clientCode = readFileSync(clientFile, "utf8");
  assert.ok(clientCode.includes(MAP_COMMENT), "dev client bundle carries an inline source map");
  assert.match(clientCode, /"data-env":\s*"development"/);
  assert.equal(existsSync(cssFile), true, "dev client emits companion CSS for style-only hot swap");
  const at = clientCode.lastIndexOf(MAP_COMMENT);
  const map = JSON.parse(Buffer.from(clientCode.slice(at + MAP_COMMENT.length).trim(), "base64").toString("utf8"));
  const clientEntry = map.sources.find((source) => source.endsWith("src/island.tsx"));
  assert.ok(clientEntry, `expected src/island.tsx in ${JSON.stringify(map.sources)}`);
  assert.equal(realpathSync(resolve(dirname(clientFile), clientEntry)), realpathSync(join(dir, "src", "island.tsx")));

  const earlier = new Date(Date.now() - 5000);
  utimesSync(hostFile, earlier, earlier);
  utimesSync(clientFile, earlier, earlier);
  const hostMtime = statSync(hostFile).mtimeMs;
  const clientMtime = statSync(clientFile).mtimeMs;
  writeFileSync(join(dir, "src", "island.css"), `${readFileSync(join(dir, "src", "island.css"), "utf8")}\n.fuyu-hello__count { color: red; }\n`);
  await session.rebuild();
  assert.equal(statSync(hostFile).mtimeMs, hostMtime, "unchanged host.js keeps its mtime on CSS-only rebuild");
  assert.equal(statSync(clientFile).mtimeMs, clientMtime, "unchanged island.js keeps its mtime on CSS-only rebuild");
  assert.match(readFileSync(cssFile, "utf8"), /color:\s*red/);
});

test("dev hashes and watches root config.schema.json and updates plugins.yml when package name changes", async () => {
  const data = join(tempDir("dev-schema-rename"), "data");
  writeFiles(data, { "plugins.yml": "[]\n" });
  const dir = copyFixture("hello", (plugin) => {
    writeFileSync(join(plugin, "config.schema.json"), `${JSON.stringify({ type: "object", properties: { city: { type: "string", default: "Shanghai" } } }, null, 2)}\n`);
    editJson(join(plugin, "package.json"), (pkg) => {
      pkg.fuyu.config = "config.schema.json";
    });
  });
  const before = snapshotPluginSources(dir);
  writeFileSync(join(dir, "config.schema.json"), `${JSON.stringify({ type: "object", properties: { city: { type: "string", default: "Beijing" } } }, null, 2)}\n`);
  assert.notEqual(snapshotPluginSources(dir), before, "root fuyu.config schema is included in source fingerprint");

  const signals = createDevSignals();
  const session = await dev(dir, {
    dataDir: data,
    debounceMs: 25,
    ...signals.options,
  });
  stops.push(() => session.close({ clean: true }));

  writeFileSync(join(dir, "config.schema.json"), `${JSON.stringify({ type: "object", properties: { city: { type: "string", default: "Shenzhen" } } }, null, 2)}\n`);
  await signals.waitFor(() => signals.rebuilt.length >= 1);
  assert.match(readFileSync(join(session.result.outDir, "config.schema.json"), "utf8"), /Shenzhen/);

  editJson(join(dir, "package.json"), (pkg) => {
    pkg.name = "@someone/fuyu-hello-renamed";
  });
  await signals.waitFor(() => signals.renamed.length === 1);
  assert.equal(signals.renamed[0].from, "@someone/fuyu-hello");
  assert.equal(signals.renamed[0].to, "@someone/fuyu-hello-renamed");
  assert.equal(session.id, "@someone/fuyu-hello-renamed");
  const yml = readFileSync(session.ymlFile, "utf8");
  assert.ok(yml.includes("@someone/fuyu-hello-renamed"), yml);
  assert.ok(!yml.includes('"@someone/fuyu-hello"\n'), yml);
});

test("dev picks up assets created after startup via source-fingerprint fallback and keeps watching them", async () => {
  const data = join(tempDir("dev-assets-late"), "data");
  writeFiles(data, { "plugins.yml": "[]\n" });
  const dir = copyFixture("hello", (plugin) => {
    copyFileSync(join(plugin, "assets", "icon.svg"), join(plugin, "icon.svg"));
    rmSync(join(plugin, "assets"), { recursive: true, force: true });
    editJson(join(plugin, "package.json"), (pkg) => {
      pkg.fuyu.icon = "icon.svg";
    });
  });

  const signals = createDevSignals();
  const session = await dev(dir, {
    dataDir: data,
    debounceMs: 25,
    ...signals.options,
  });
  stops.push(() => session.close({ clean: true }));

  mkdirSync(join(dir, "assets"), { recursive: true });
  writeFileSync(join(dir, "assets", "note.txt"), "first\n");
  await signals.waitFor(() => signals.rebuilt.length >= 1 && existsSync(join(session.result.outDir, "assets", "note.txt")));
  assert.equal(readFileSync(join(session.result.outDir, "assets", "note.txt"), "utf8"), "first\n");

  const buildsAfterCreate = signals.rebuilt.length;
  writeFileSync(join(dir, "assets", "note.txt"), "second\n");
  await signals.waitFor(() => signals.rebuilt.length > buildsAfterCreate && readFileSync(join(session.result.outDir, "assets", "note.txt"), "utf8") === "second\n");
});
