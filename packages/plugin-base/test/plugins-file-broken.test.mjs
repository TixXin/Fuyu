import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { until, workspace } from "./workspace.mjs";

const MAIN = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup) await step();
});

const PLAIN = (id) => `export const name = ${JSON.stringify(id)};
export function apply(ctx) {
  globalThis.brokenFileProbe ??= {};
  globalThis.brokenFileProbe[${JSON.stringify(id)}] = true;
}
`;

const CATALOG = {
  format: 1,
  plugins: [
    { id: "keeper", kind: "builtin", root: "keeper", host: "index.mjs" },
    { id: "core", kind: "essential", root: "core", host: "index.mjs" },
  ],
};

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
      displayName: { "zh-CN": "测试", en: "Test" },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.png",
      categories: ["utilities"],
      host: "host.mjs",
    },
  });
}

function space(pluginsYml, extra = {}) {
  const made = workspace({
    "app/builtins.json": JSON.stringify(CATALOG),
    "app/keeper/index.mjs": PLAIN("keeper"),
    "app/core/index.mjs": PLAIN("core"),
    "data/plugins.yml": pluginsYml,
    "data/mine.mjs": PLAIN("mine"),
    ...extra,
  });
  cleanup.push(made.remove);
  return { ...made, app: join(made.dir, "app"), data: join(made.dir, "data") };
}

async function open(made, options = {}) {
  const host = await startHost({ dir: made.data, builtins: made.app, ...options });
  cleanup.push(() => host.stop());
  await host.settle();
  return host;
}

const byId = (host, id) => host.status().find((entry) => entry.id === id);

test("unparseable plugins.yml still loads built-ins by default, backs up the file without overwriting it, and reports configError", async () => {
  const broken = "foo: [unclosed\nbar: :\n";
  const made = space(broken);
  const host = await open(made, { watch: true });
  assert.equal(byId(host, "keeper")?.state, "running");
  assert.equal(byId(host, "core")?.state, "running");
  assert.equal(readFileSync(join(made.data, "plugins.yml"), "utf8"), broken);
  const backups = readdirSync(made.data).filter((name) => name.startsWith("plugins.yml.broken-"));
  assert.equal(backups.length, 1);
  assert.equal(readFileSync(join(made.data, backups[0]), "utf8"), broken);
  const err = host.info().configError;
  assert.equal(err?.kind, "corrupt");
  assert.equal(err?.backup, join(made.data, backups[0]));
  assert.ok(err?.message.length > 0);
  assert.ok(host.logs.some((entry) => entry.type === "error" && entry.text.includes("plugins.yml")));

  made.write({ "data/plugins.yml": "- id: keeper\n  disabled: true\n" });
  assert.ok(await until(() => byId(host, "keeper")?.state === "disabled" && host.info().configError === null));
});

test("non-array plugins.yml falls back to default built-ins and preserves a backup", async () => {
  const broken = "keeper:\n  disabled: true\n";
  const made = space(broken);
  const host = await open(made);
  assert.equal(byId(host, "keeper")?.state, "running");
  assert.equal(byId(host, "core")?.state, "running");
  assert.equal(readFileSync(join(made.data, "plugins.yml"), "utf8"), broken);
  assert.equal(host.info().configError?.kind, "corrupt");
  const backups = readdirSync(made.data).filter((name) => name.startsWith("plugins.yml.broken-"));
  assert.equal(backups.length, 1);
});

test("malformed individual entries are skipped with a warning while valid entries still load", async () => {
  const yml = [
    "- id: keeper",
    "  disabled: true",
    "- 123",
    "-",
    "- id: bad-syntax",
    "  config: [unclosed",
    "- id: 99",
    "  bogus: true",
    "- id: mine",
    "  name: ./mine.mjs",
    "",
  ].join("\n");
  const made = space(yml);
  const host = await open(made);
  assert.equal(byId(host, "keeper")?.state, "disabled");
  assert.equal(byId(host, "core")?.state, "running");
  assert.equal(byId(host, "mine")?.state, "running");
  assert.equal(byId(host, "bad-syntax"), undefined);
  assert.equal(readFileSync(join(made.data, "plugins.yml"), "utf8"), yml);
  assert.equal(host.info().configError?.kind, "partial");
  assert.ok(host.info().configError.skipped >= 3);
  assert.ok(host.logs.some((entry) => entry.type === "warn" && entry.text.includes("plugins.yml")));
});

test("broken or non-boolean trusted fields never grant trust to manual plugins", async () => {
  const yml = [
    '- id: "@ann/str-trust"',
    "  source: manual",
    '  trusted: "true"',
    '- id: "@ann/broken-trust"',
    "  source: manual",
    "  trusted: [unclosed",
    "",
  ].join("\n");
  const made = space(yml, {
    "data/packages/@ann/str-trust/package.json": manifest("@ann/str-trust"),
    "data/packages/@ann/str-trust/host.mjs": PLAIN("str-trust"),
    "data/packages/@ann/broken-trust/package.json": manifest("@ann/broken-trust"),
    "data/packages/@ann/broken-trust/host.mjs": PLAIN("broken-trust"),
  });
  const host = await open(made, { tier: "main", appVersion: "0.6.0", enableWorkerPool: false });
  assert.deepEqual(host.restrictedIds(), ["@ann/str-trust"]);
  assert.equal(byId(host, "@ann/broken-trust"), undefined);
  assert.equal(host.info().configError?.kind, "partial");
});

test("host main process ready notification reports configError and includes built-ins when plugins.yml is broken", async () => {
  const made = space(":::[broken\n");
  const child = spawn(
    process.execPath,
    ["--disallow-code-generation-from-strings", MAIN, "--dir", made.data, "--builtins", made.app, "--watch"],
    { stdio: ["pipe", "pipe", "pipe"] },
  );
  cleanup.push(() => child.kill());
  const lines = createInterface({ input: child.stdout });
  const ready = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("timed out waiting for ready")), 10000);
    lines.on("line", (line) => {
      const msg = JSON.parse(line);
      if (msg.method === "ready") {
        clearTimeout(timer);
        resolve(msg.params);
      }
    });
    child.on("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`host exited early with code ${code}`));
    });
  });
  assert.equal(ready.configError?.kind, "corrupt");
  assert.ok(ready.plugins.some((entry) => entry.id === "keeper" && entry.state === "running"));
  assert.ok(ready.plugins.some((entry) => entry.id === "core" && entry.state === "running"));
  child.kill();
});

const includeOf = (host) => [...host.ctx.loader.entries()].find((entry) => entry.subtree?.filename?.endsWith("plugins.yml"))?.subtree;

test("rereading a corrupt plugins.yml keeps configError and write protection until read finishes, then clears on partial or full recovery", async () => {
  const broken = "foo: [unclosed\nbar: :\n";
  const made = space(broken);
  const host = await open(made);
  const include = includeOf(host);
  const filePath = join(made.data, "plugins.yml");

  const fs = host.ctx.std.fs;
  const origFile = fs.file.bind(fs);
  let releaseRead = null;
  let enteredRead = null;
  const readEntered = new Promise((resolve) => {
    enteredRead = resolve;
  });
  fs.file = (url, ...rest) => {
    const handle = origFile(url, ...rest);
    if (String(url) !== include.url.href) return handle;
    return {
      ...handle,
      text: async () => {
        enteredRead();
        await new Promise((resolve) => {
          releaseRead = resolve;
        });
        return handle.text();
      },
    };
  };

  const refreshing = include.refresh();
  await readEntered;
  assert.equal(host.info().configError?.kind, "corrupt");
  await include.update("keeper", { disabled: true });
  assert.equal(readFileSync(filePath, "utf8"), broken);
  fs.file = origFile;
  releaseRead();
  await refreshing;

  assert.equal(host.info().configError?.kind, "corrupt");
  const backupsAfterReread = readdirSync(made.data).filter((name) => name.startsWith("plugins.yml.broken-"));
  assert.equal(backupsAfterReread.length, 1);

  await include.update("keeper", { disabled: false });
  await include.flush();
  assert.equal(readFileSync(filePath, "utf8"), broken);

  const partialYml = ["- id: mine", "  name: ./mine.mjs", "- id: broken", "  config: [unclosed", ""].join("\n");
  made.write({ "data/plugins.yml": partialYml });
  await include.refresh();
  await host.settle();
  assert.equal(host.info().configError?.kind, "partial");
  assert.equal(byId(host, "mine")?.state, "running");

  await include.update("keeper", { disabled: true });
  await include.flush();
  assert.equal(readFileSync(filePath, "utf8"), partialYml);

  const validYml = ["- id: mine", "  name: ./mine.mjs", ""].join("\n");
  made.write({ "data/plugins.yml": validYml });
  await include.refresh();
  await host.settle();
  assert.equal(host.info().configError, null);
  assert.equal(byId(host, "mine")?.state, "running");

  await include.update("mine", { disabled: true });
  await include.flush();
  assert.match(readFileSync(filePath, "utf8"), /id:\s*mine[\s\S]*disabled:\s*true/);
});

test("rereading an unchanged partial plugins.yml preserves write protection until the user fixes the file", async () => {
  const partialYml = ["- id: mine", "  name: ./mine.mjs", "- id: 99", "  bogus: true", ""].join("\n");
  const made = space(partialYml);
  const host = await open(made);
  const include = includeOf(host);
  const filePath = join(made.data, "plugins.yml");

  assert.equal(host.info().configError?.kind, "partial");
  await include.refresh();
  assert.equal(host.info().configError?.kind, "partial");

  await include.update("keeper", { disabled: true });
  await include.flush();
  assert.equal(readFileSync(filePath, "utf8"), partialYml);

  const validYml = ["- id: mine", "  name: ./mine.mjs", ""].join("\n");
  made.write({ "data/plugins.yml": validYml });
  await include.refresh();
  await host.settle();
  assert.equal(host.info().configError, null);

  await include.update("mine", { disabled: true });
  await include.flush();
  assert.match(readFileSync(filePath, "utf8"), /id:\s*mine[\s\S]*disabled:\s*true/);
});
