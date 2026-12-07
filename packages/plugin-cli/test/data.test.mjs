import assert from "node:assert/strict";
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { CONFIG_FILE, DATA_DIR, dataDirOf } from "@fuyu/plugin-base/host";
import { run } from "../src/index.mjs";
import { resetPluginData } from "../src/data/command.mjs";
import { pluginDataFolder, secretsIndexFile } from "../src/data/inspect.mjs";
import { devLogFile, hostInfoFile } from "../src/devlog/read.mjs";
import { capture, copyFixture, tempDir, writeFiles } from "./helpers.mjs";

const ID = "@someone/fuyu-hello";

function setup({ source = "dev" } = {}) {
  const home = tempDir("home");
  const dataDir = join(home, "plugins-v3");
  const entry = source === "dev" ? `- id: "${ID}"\n  source: dev\n  path: "/tmp/hello/build/package"\n` : `- id: "${ID}"\n  source: market\n`;
  writeFiles(dataDir, {
    "plugins.yml": `- id: "@fuyu/weather"\n  source: market\n${entry}`,
    [`data/${ID}/config.json`]: `${JSON.stringify({ city: "Hangzhou", unit: "c" })}\n`,
    [`data/${ID}/cache/today.json`]: "[1,2,3]\n",
    "data/@fuyu/weather/config.json": "{}\n",
  });
  writeFileSync(join(home, "plugin-secrets.json"), `${JSON.stringify({ [ID]: ["token", "refresh"], "@fuyu/weather": ["key"] })}\n`);
  return { dir: copyFixture(), dataDir, folder: join(dataDir, "data", ...ID.split("/")) };
}

test("data finds the folders where the plugin host keeps a plugin's data, settings and secret names", () => {
  const dataDir = tempDir();
  assert.equal(pluginDataFolder(dataDir, ID), dataDirOf(join(dataDir, DATA_DIR), ID));
  assert.equal(CONFIG_FILE, "config.json");
  assert.equal(secretsIndexFile(join(dataDir, "plugins-v3")), join(dataDir, "plugin-secrets.json"));
  assert.throws(() => pluginDataFolder(dataDir, "../escape"));
});

test("data lists a plugin's files, settings and secret names, never another plugin's", async () => {
  const { dir, dataDir } = setup();
  const plain = capture(dir);
  assert.equal(await run(["data", "--data-dir", dataDir], plain.io), 0, plain.stderr());
  const text = plain.stdout();
  assert.match(text, /@someone\/fuyu-hello \(dev entry in .*plugins\.yml\)/);
  assert.match(text, /\(2 files, /);
  assert.match(text, /cache\/today\.json/);
  assert.match(text, /"city": "Hangzhou"/);
  assert.match(text, /secrets +refresh, token \(in the system credential store; values are not shown\)/);
  assert.doesNotMatch(text, /weather|\bkey\b/);

  const json = capture(dir);
  assert.equal(await run(["data", "--data-dir", dataDir, "--json"], json.io), 0);
  const report = JSON.parse(json.stdout());
  assert.deepEqual(report.files.map((file) => file.path), ["cache/today.json", "config.json"]);
  assert.deepEqual(report.settings, { city: "Hangzhou", unit: "c" });
  assert.deepEqual(report.secrets, ["refresh", "token"]);
  assert.deepEqual(report.entry, { source: "dev", path: "/tmp/hello/build/package", disabled: false });

  const empty = capture(dir);
  assert.equal(await run(["data", "--data-dir", tempDir()], empty.io), 0);
  assert.match(empty.stdout(), /empty: the plugin has not written anything/);
  assert.match(empty.stdout(), /settings +none saved/);
});

test("data --reset asks first, and without a terminal needs --yes", async () => {
  const { dir, dataDir, folder } = setup();
  const out = capture(dir);
  out.io.stdin = { isTTY: false };
  assert.equal(await run(["data", "--data-dir", dataDir, "--reset"], out.io), 1);
  assert.match(out.stderr(), /add --yes/);
  assert.ok(existsSync(folder), "nothing is deleted without a confirmation");
});

test("data --reset clears a development plugin's folder; with Fuyu closed plugins.yml stays as it was", async () => {
  const { dir, dataDir, folder } = setup();
  const before = readFileSync(join(dataDir, "plugins.yml"), "utf8");
  const out = capture(dir);
  assert.equal(await run(["data", "--data-dir", dataDir, "--reset", "--yes"], out.io), 0, out.stderr());
  assert.equal(existsSync(folder), false);
  assert.ok(existsSync(join(dataDir, "data", "@fuyu", "weather", "config.json")), "other plugins keep their data");
  assert.equal(readFileSync(join(dataDir, "plugins.yml"), "utf8"), before);
  assert.match(out.stdout(), /secrets kept: refresh, token/);
});

test("data --reset with Fuyu running turns the plugin off, waits for it to stop, clears and turns it back on", async () => {
  const { dataDir, folder } = setup();
  const yml = join(dataDir, "plugins.yml");
  mkdirSync(dirname(hostInfoFile(dataDir)), { recursive: true });
  writeFileSync(hostInfoFile(dataDir), JSON.stringify({ pid: process.pid, startedAt: Date.now() }));
  const seen = [];
  const fakeHost = setInterval(() => {
    const text = readFileSync(yml, "utf8");
    const off = /id: "@someone\/fuyu-hello"\n {2}source: dev\n {2}path: [^\n]+\n {2}disabled: true/.test(text);
    if (seen.at(-1) === off) return;
    seen.push(off);
    if (off) {
      assert.ok(existsSync(folder), "the folder is still there while the plugin is stopping");
      appendFileSync(devLogFile(dataDir, ID), `${JSON.stringify({ at: Date.now(), kind: "status", level: "info", state: "disabled" })}\n`);
    }
  }, 20);
  mkdirSync(dirname(devLogFile(dataDir, ID)), { recursive: true });
  try {
    const result = await resetPluginData({ dataDir, id: ID, out: { out: () => {}, show: (path) => path } });
    assert.deepEqual([result.running, result.stopped], [true, true]);
  } finally {
    clearInterval(fakeHost);
  }
  assert.equal(existsSync(folder), false);
  assert.ok(seen.includes(true), "the plugin was turned off first");
  const after = readFileSync(yml, "utf8");
  assert.match(after, /id: "@someone\/fuyu-hello"\n {2}source: dev\n {2}path: "\/tmp\/hello\/build\/package"\n/);
  assert.doesNotMatch(after, /disabled/);
  assert.match(after, /@fuyu\/weather/);
});

test("data --reset refuses a plugin that is not a development plugin", async () => {
  const { dir, dataDir, folder } = setup({ source: "market" });
  const out = capture(dir);
  assert.equal(await run(["data", "--data-dir", dataDir, "--reset", "--yes"], out.io), 1);
  assert.match(out.stderr(), /not a development plugin/);
  assert.ok(existsSync(folder));
});
