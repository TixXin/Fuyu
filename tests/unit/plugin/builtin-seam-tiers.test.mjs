import assert from "node:assert/strict";
import { appendFileSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { launch, window as openWindow } from "../../../packages/plugin-base/test/peer-harness.mjs";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";

const OFFICIAL = fileURLToPath(new URL("../../../plugins/v3/official/", import.meta.url));
const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const SEAM_PLUGINS = ["calculator", "launcher", "file-search", "ecdict", "image-host"];
const WORKER_PLUGIN = "world-clock";
const PACK_CONCURRENCY = 4;

const BRIDGED = {
  "package.json": JSON.stringify({
    name: "@ann/bridged", version: "1.0.0", type: "module", license: "MIT", repository: "github:ann/bridged", engines: { fuyu: ">=0.3.18-beta.1" },
    fuyu: { manifest: 1, displayName: { "zh-CN": "过桥", en: "Bridged" }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs", inject: { required: ["extensions"] } },
  }),
  "icon.svg": "<svg/>",
  "host.mjs": `export const inject = ["extensions"];
export function apply(ctx) {
  ctx.extensions.contribute("search.sources/v1", {
    id: "bridged",
    data: { id: "bridged", label: { "zh-CN": "过桥", en: "Bridged" }, hasSearch: true },
    handler: ({ text }) => [{ id: text, title: "bridged " + text }],
  });
}
`,
};

const THIRD_PARTY_SEAM = {
  "package.json": JSON.stringify({
    name: "@ann/seam-direct", version: "1.0.0", type: "module", license: "MIT", repository: "github:ann/seam-direct", engines: { fuyu: ">=0.3.18-beta.1" },
    fuyu: { manifest: 1, displayName: { "zh-CN": "接缝", en: "Seam" }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs", inject: { optional: ["search.sources"] } },
  }),
  "icon.svg": "<svg/>",
  "host.mjs": "export function apply() {}\n",
};

const scratch = realpathSync(mkdtempSync(join(tmpdir(), "fuyu-seam-tiers-")));
after(() => rmSync(scratch, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }));

let mainHost;
let call;
let results;
const resultWaiters = new Set();

const service = (name, method, params) => call("service.call", { service: name, method, params });
const statusOf = async (id) => (await call("status")).find((item) => item.id === id);
const tierOf = async (id) => (await statusOf(id))?.tier ?? "main";

async function waitFor(check, label) {
  for (;;) {
    const down = mainHost?.closedReason?.();
    if (down) throw new Error(`main host exited while waiting for ${label}: ${down}`);
    if (await check()) return;
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
}

async function packAll(names) {
  const queue = [...names];
  const packed = new Map();
  const workers = Array.from({ length: Math.min(PACK_CONCURRENCY, queue.length) }, async () => {
    while (queue.length > 0) {
      const name = queue.shift();
      packed.set(name, await pack(join(OFFICIAL, name), { official: true, allowExperimental: false, outDir: join(scratch, "built", name), packDir: join(scratch, "packed") }));
    }
  });
  await Promise.all(workers);
  return names.map((name) => packed.get(name));
}

let asked = 0;

async function ask(text) {
  const seq = ++asked;
  const first = await service("search/v1", "query", { seq, text, source: null, locale: "en" });
  const done = () => first.pending.every((id) => results.some((item) => item.seq === seq && item.source === id));
  if (!done()) {
    await new Promise((resolve, reject) => {
      const check = () => {
        const down = mainHost?.closedReason?.();
        if (down) {
          resultWaiters.delete(check);
          reject(new Error(`main host exited while waiting for ${text}: ${down}`));
          return;
        }
        if (done()) {
          resultWaiters.delete(check);
          resolve();
        }
      };
      resultWaiters.add(check);
      void mainHost.exited.then(check);
      check();
    });
  }
  return [...first.items, ...results.filter((item) => item.seq === seq).flatMap((item) => item.items)];
}

before(async () => {
  const dir = join(scratch, "host");
  mkdirSync(dir, { recursive: true });
  const packedList = await packAll([...SEAM_PLUGINS, WORKER_PLUGIN]);
  for (const packed of packedList) {
    installPackage(packed.file, { dir, source: "market", official: true, expectedSha256: packed.sha256 });
  }
  const bridged = join(dir, "packages", "@ann", "bridged");
  mkdirSync(bridged, { recursive: true });
  for (const [file, text] of Object.entries(BRIDGED)) writeFileSync(join(bridged, file), text);
  const seamDirect = join(dir, "packages", "@ann", "seam-direct");
  mkdirSync(seamDirect, { recursive: true });
  for (const [file, text] of Object.entries(THIRD_PARTY_SEAM)) writeFileSync(join(seamDirect, file), text);
  appendFileSync(join(dir, "plugins.yml"), '- id: "@ann/bridged"\n  source: market\n- id: "@ann/seam-direct"\n  source: market\n');
  const apps = join(scratch, "apps");
  mkdirSync(apps, { recursive: true });
  if (process.platform === "darwin") mkdirSync(join(apps, "Seam Notepad.app"));
  else writeFileSync(join(apps, "Seam Notepad.lnk"), "");
  process.env.FUYU_LAUNCHER_APP_DIRS = apps;
  const main = launch(dir, ["--tier", "main", "--builtins", BUILTINS, "--app-version", "0.4.0"]);
  mainHost = main;
  delete process.env.FUYU_LAUNCHER_APP_DIRS;
  main.onRequest((method) => (method === "translator.engines" ? { engines: [] } : method === "pluginKernel.secretList" ? { names: [] } : null));
  const ready = await main.next((message) => message.method === "ready" || message.method === "fatal", null);
  assert.equal(ready.method, "ready", JSON.stringify(ready));
  results = [];
  call = await openWindow(ready.params.windows.port, ready.params.windows.token, "island", {
    onEvent: (name, data) => {
      if (name === "service" && data?.service === "search/v1" && data?.event === "results") {
        results.push(data.data);
        for (const check of [...resultWaiters]) check();
      }
    },
  });
  await call("service.on", { service: "search/v1", event: "results" });
});

test("the packed calculator, launcher and file search answer unified search in a real main host with its worker pool", async () => {
  await waitFor(async () => {
    const { sources } = await service("search/v1", "sources", {});
    return ["@fuyu/calculator", "@fuyu/launcher", "@fuyu/file-search"].every((id) => sources.some((source) => source.id === id && source.plugin === id));
  }, "the three plugins' search sources");
  for (const [text, answer] of [["12+30*2", "72"], ["1km to m", "1000"]]) {
    const found = (await ask(text)).find((item) => item.source === "@fuyu/calculator");
    assert.ok(found, `the calculator answers ${text}`);
    assert.equal((await service("search/v1", "run", { source: found.source, id: found.id, text, locale: "en" })).copy, answer);
  }
  if (process.platform === "darwin" || process.platform === "win32") {
    const { items } = await service("search/v1", "catalog", { locale: "en" });
    assert.equal(items.find((item) => item.source === "@fuyu/launcher")?.title, "Seam Notepad");
  }
});

test("the packed offline dictionary is listed as a translation engine and translates", async () => {
  await waitFor(async () => (await service("translator/v1", "engines", {})).engines.some((item) => item.engine === "ecdict"), "the ecdict engine");
  const { engine, text } = await service("translator/v1", "translate", { text: "apple", direction: "en-zh", engine: { engine: "ecdict" } });
  assert.equal(engine, "ecdict");
  assert.match(text, /苹果/);
});

test("the packed image host puts its button on the screenshot card and answers a press", async () => {
  await waitFor(async () => (await service("screenshot.actions/v1", "list", {})).actions.some((item) => item.id === "image-host.upload"), "the upload action");
  const pressed = await service("screenshot.actions/v1", "run", { id: "image-host.upload", context: { path: join(scratch, "shot.png"), locale: "en" } });
  assert.match(pressed.message, /Set up the image host first/);
});

test("verified official plugins and third-party plugins using a built-in seam stay in main host, while other third-party plugins use the worker pool", async () => {
  await waitFor(async () => (await statusOf(`@fuyu/${WORKER_PLUGIN}`))?.state === "running", "the world clock to run");
  await waitFor(async () => (await statusOf("@ann/seam-direct"))?.state === "running", "the seam-direct third-party plugin to run");
  assert.equal(await tierOf(`@fuyu/${WORKER_PLUGIN}`), "main");
  assert.equal(await tierOf("@ann/seam-direct"), "main");
  for (const name of SEAM_PLUGINS) {
    const status = await statusOf(`@fuyu/${name}`);
    assert.deepEqual([name, status.state, status.tier ?? "main"], [name, "running", "main"]);
  }
});

test("a source contributed through ctx.extensions crosses the thread, so its plugin stays in the worker pool", async () => {
  await waitFor(async () => (await service("search/v1", "sources", {})).sources.some((source) => source.id === "bridged"), "the bridged source");
  assert.ok((await ask("hello")).some((item) => item.source === "bridged" && item.title === "bridged hello"));
  assert.equal(await tierOf("@ann/bridged"), "worker");
});
