import assert from "node:assert/strict";
import { existsSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { DEV_LOG_DIR, DEV_LOG_HOST, DevLog, devLogFile } from "../src/host/dev-log.mjs";
import { sleep, until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup) await step();
});

function manifest(name, app = {}) {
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
      ...app,
    },
  });
}

const devEntry = (id, folder) => `- id: "${id}"\n  source: dev\n  path: ../${folder}\n`;

function space(files) {
  const made = workspace(files);
  cleanup.push(made.remove);
  return { ...made, data: join(made.dir, "data") };
}

async function open(made, options = {}) {
  const host = await startHost({ dir: made.data, watch: true, ...options });
  cleanup.push(() => host.stop());
  await host.settle();
  return host;
}

function records(made, id) {
  const file = devLogFile(made.data, id);
  if (!existsSync(file)) return [];
  return readFileSync(file, "utf8")
    .replace(/\r\n/g, "\n")
    .split("\n")
    .filter(Boolean)
    .map((line) => JSON.parse(line));
}

test("a development plugin reloads when its build changes, in a host started without --dev", async () => {
  const version = (n) => `export const name = "hello";\nexport function apply() {\n  globalThis.devReloadProbe = ${n};\n}\n`;
  const made = space({
    "data/plugins.yml": devEntry("@ann/hello", "build/package"),
    "build/package/package.json": manifest("@ann/hello"),
    "build/package/dist/host.js": version(1),
  });
  const host = await open(made);
  assert.equal(host.status().find((entry) => entry.id === "@ann/hello")?.state, "running");
  assert.equal(globalThis.devReloadProbe, 1);
  let reloaded = false;
  for (let round = 0; round < 16 && !reloaded; round += 1) {
    made.write({ "build/package/dist/host.js": version(2), "build/package/package.json": manifest("@ann/hello") });
    reloaded = await until(() => globalThis.devReloadProbe === 2, 500);
  }
  assert.ok(reloaded, "the rebuilt host code ran without restarting the host");
  assert.ok(await until(() => records(made, "@ann/hello").some((record) => record.kind === "reload")), "the reload is in the development log");
});

test("development plugins log console output, faults and states to dev-logs; installed plugins write nothing", async () => {
  const chatty = `export const name = "chatty";
export function apply(ctx) {
  console.log("hello from", { plugin: "chatty" });
  console.warn("careful");
  ctx.on("probe/boom", () => {
    throw new Error("boom in a listener");
  });
}
`;
  const quiet = `export const name = "weather";\nexport function apply() {\n  console.log("market plugin output");\n}\n`;
  const made = space({
    "data/plugins.yml": `${devEntry("@ann/chatty", "chatty")}${devEntry("@ann/broken", "broken")}- id: "@ann/weather"\n  source: market\n`,
    "chatty/package.json": manifest("@ann/chatty"),
    "chatty/dist/host.js": chatty,
    "broken/package.json": manifest("@ann/broken"),
    "broken/dist/host.js": `export const name = "broken";\nexport function apply() {\n  throw new Error("broken on purpose");\n}\n`,
    "data/packages/@ann/weather/package.json": manifest("@ann/weather"),
    "data/packages/@ann/weather/dist/host.js": quiet,
  });
  const host = await open(made);
  host.ctx.emit("probe/boom");

  assert.ok(await until(() => records(made, "@ann/chatty").some((record) => record.kind === "error")));
  assert.ok(await until(() => records(made, "@ann/chatty").some((record) => record.kind === "status" && record.state === "running")));
  const chattyLog = records(made, "@ann/chatty");
  assert.deepEqual(
    chattyLog.filter((record) => record.kind === "log").map(({ level, text }) => [level, text]),
    [
      ["info", "hello from { plugin: 'chatty' }"],
      ["warn", "careful"],
    ],
  );
  assert.match(chattyLog.find((record) => record.kind === "error").text, /boom in a listener/);

  assert.ok(await until(() => records(made, "@ann/broken").some((record) => record.state === "failed")));
  assert.match(records(made, "@ann/broken").find((record) => record.state === "failed").error, /broken on purpose/);

  assert.equal(host.status().find((entry) => entry.id === "@ann/weather")?.state, "running");
  assert.equal(existsSync(devLogFile(made.data, "@ann/weather")), false, "a market plugin's output is not written to disk");
  const info = JSON.parse(readFileSync(join(made.data, DEV_LOG_DIR, DEV_LOG_HOST), "utf8"));
  assert.equal(info.pid, process.pid);
  await host.stop();
  assert.equal(existsSync(join(made.data, DEV_LOG_DIR, DEV_LOG_HOST)), false, "a stopped host takes its process file away");
});

test("a development log moves to .old once it passes the size limit", async () => {
  const made = space({ "data/.keep": "" });
  const ctx = { loader: { entries: () => [{ options: { id: "@ann/loud", source: "dev" } }] } };
  const log = new DevLog({ dir: made.data, ctx, limit: 400 });
  for (let n = 0; n < 20; n += 1) log.console("@ann/loud", "info", [`line ${n} ${"x".repeat(40)}`]);
  await sleep(0);
  const file = devLogFile(made.data, "@ann/loud");
  assert.ok(statSync(file).size <= 400, `the live file stays under the limit, got ${statSync(file).size}`);
  assert.ok(existsSync(`${file}.old`), "the previous lines are kept in .old");
  assert.equal(log.console("@ann/other", "info", ["x"]), undefined);
  assert.equal(existsSync(devLogFile(made.data, "@ann/other")), false, "only plugins with source: dev are written");
});

test("editing client JS or CSS in a dev plugin updates client versions without restarting the host fiber", async () => {
  globalThis.splitReloadProbe = { applies: 0, disposes: 0 };
  const hostCode = (tag) => `export const name = "split";
export function apply(ctx) {
  globalThis.splitReloadProbe.applies += 1;
  globalThis.splitReloadProbe.tag = ${JSON.stringify(tag)};
  ctx.effect(() => () => {
    globalThis.splitReloadProbe.disposes += 1;
  });
}
`;
  const pkg = manifest("@ann/split", { host: "dist/host.js", client: { island: "dist/island.js" } });
  const made = space({
    "data/plugins.yml": devEntry("@ann/split", "build/package"),
    "build/package/package.json": pkg,
    "build/package/dist/host.js": hostCode("v1"),
    "build/package/dist/island.js": 'export default () => "js-v1";\n',
    "build/package/dist/island.css": ".card { color: blue; }\n",
  });
  const host = await open(made);
  assert.equal(globalThis.splitReloadProbe.applies, 1);
  assert.equal(globalThis.splitReloadProbe.disposes, 0);
  const firstClient = host.clients("island").find((item) => item.plugin === "@ann/split");
  assert.equal(firstClient.stylePath, "dev/@ann/split/dist/island.css");
  const initialJsVersion = firstClient.version;
  const initialCssVersion = firstClient.styleVersion;

  let cssUpdated = false;
  for (let round = 0; round < 16 && !cssUpdated; round += 1) {
    made.write({ "build/package/dist/island.css": `.card { color: red; padding: ${round + 1}px; }\n` });
    cssUpdated = await until(() => {
      const current = host.clients("island").find((item) => item.plugin === "@ann/split");
      return Boolean(current && current.styleVersion !== initialCssVersion);
    }, 500);
  }
  assert.ok(cssUpdated, "client styleVersion updated on CSS change");
  assert.equal(host.clients("island").find((item) => item.plugin === "@ann/split").version, initialJsVersion, "JS version stayed unchanged on CSS-only change");
  assert.equal(globalThis.splitReloadProbe.applies, 1, "host fiber did not restart on CSS change");
  assert.equal(globalThis.splitReloadProbe.disposes, 0, "host effects/windows were not torn down on CSS change");

  let jsUpdated = false;
  for (let round = 0; round < 16 && !jsUpdated; round += 1) {
    made.write({ "build/package/dist/island.js": `export default () => "js-v2-${round}";\n` });
    jsUpdated = await until(() => {
      const current = host.clients("island").find((item) => item.plugin === "@ann/split");
      return Boolean(current && current.version !== initialJsVersion);
    }, 500);
  }
  assert.ok(jsUpdated, "client JS version updated on TSX/JS change");
  assert.equal(globalThis.splitReloadProbe.applies, 1, "host fiber did not restart on client JS change");
  assert.equal(globalThis.splitReloadProbe.disposes, 0, "host effects/windows were not torn down on client JS change");

  let hostReloaded = false;
  for (let round = 0; round < 16 && !hostReloaded; round += 1) {
    made.write({ "build/package/dist/host.js": hostCode(`v2-${round}`) });
    hostReloaded = await until(() => globalThis.splitReloadProbe.applies >= 2, 500);
  }
  assert.ok(hostReloaded, "editing host.js still reloads the host fiber");
  assert.equal(globalThis.splitReloadProbe.disposes, 1);
});
