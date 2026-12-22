import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { checkPluginName, manifestSchema } from "@fuyu/plugin-manifest";
import { check, pluginDataFolder, run } from "../src/index.mjs";
import { capture, copyFixture, editJson, gitRepo, tempDir, writeFiles } from "./helpers.mjs";

const BOM = "\uFEFF";
const BIN = fileURLToPath(new URL("../bin/fuyu-plugin.mjs", import.meta.url));

async function cli(cwd, ...argv) {
  const out = capture(cwd);
  const code = await run(argv, out.io);
  return { code, stdout: out.stdout(), stderr: out.stderr() };
}

test("dev --clean leaves an installed copy of the plugin alone and says when there is no dev entry", async () => {
  const dir = copyFixture();
  const dataDir = tempDir();
  const yml = join(dataDir, "plugins.yml");
  const missing = await cli(dir, "dev", "--clean", "--data-dir", dataDir);
  assert.equal(missing.code, 0);
  assert.match(missing.stdout, /^no dev entry for @someone\/fuyu-hello/);

  const installed = '- id: "@someone/fuyu-hello"\n  source: market\n';
  writeFileSync(yml, installed);
  const kept = await cli(dir, "dev", "--clean", "--data-dir", dataDir);
  assert.match(kept.stdout, /^no dev entry for/);
  assert.equal(readFileSync(yml, "utf8"), installed);

  await cli(dir, "dev", "--once", "--data-dir", dataDir);
  const removed = await cli(dir, "dev", "--clean", "--data-dir", dataDir);
  assert.match(removed.stdout, /^removed dev entry @someone\/fuyu-hello/);
  assert.equal(readFileSync(yml, "utf8").trim(), "[]");
});

test("dev prints where a failed rebuild went wrong, and both names when the plugin is renamed", { timeout: 60_000 }, async (t) => {
  const dir = copyFixture();
  const child = spawn(process.execPath, [BIN, "dev", "--data-dir", tempDir()], { cwd: dir, stdio: ["ignore", "pipe", "pipe"] });
  t.after(() => child.kill());
  let output = "";
  for (const stream of [child.stdout, child.stderr]) stream.setEncoding("utf8").on("data", (chunk) => (output += chunk));
  const shows = async (pattern) => {
    while (!pattern.test(output)) {
      t.signal.throwIfAborted();
      await new Promise((done) => setTimeout(done, 50));
    }
  };
  const host = join(dir, "src/host.ts");
  const source = readFileSync(host, "utf8");
  await shows(/dev @someone\/fuyu-hello/);
  writeFileSync(host, "export const broken = ;\n");
  await shows(/failed to build/);
  await shows(/src\/host\.ts:1:/);
  writeFileSync(host, source);
  editJson(join(dir, "package.json"), (pkg) => (pkg.name = "@someone/renamed"));
  await shows(/rebuilt @someone\/renamed/);
  assert.match(output, /warning: plugin renamed from @someone\/fuyu-hello to @someone\/renamed/);
});

test("check refuses what pack would refuse", async () => {
  const dir = copyFixture("hello", (root) => {
    writeFiles(root, { "assets/big.dat": randomBytes(21 * 1024 * 1024) });
    editJson(join(root, "package.json"), (pkg) => (pkg.files = [...(pkg.files ?? []), "assets"]));
  });
  const packed = await cli(dir, "pack");
  assert.equal(packed.code, 1, packed.stdout);
  const result = await check(dir);
  assert.equal(result.ok, false);
  const issue = result.errors.find((item) => item.code === "package");
  assert.match(issue?.message ?? "", /over 20971520/);
  assert.ok(issue.fix);
});

test("check --json answers for a folder or package.json it cannot read, without advice about something else", async () => {
  const empty = tempDir();
  const gone = await cli(empty, "check", "nowhere", "--json");
  assert.equal(gone.code, 1);
  assert.match(JSON.parse(gone.stdout).errors[0].message, /there is no folder .*nowhere/);
  for (const text of ["{ nope", "null", "[]"]) {
    writeFileSync(join(empty, "package.json"), text);
    const { code, stdout } = await cli(empty, "check", "--json");
    assert.equal(code, 1);
    const { errors } = JSON.parse(stdout);
    assert.match(errors[0].message, /package\.json/);
    assert.deepEqual(errors.filter((issue) => issue.code.startsWith("review:")), [], text);
  }
});

test("a package.json holding null or a list is refused by name in every command that reads it", async () => {
  for (const text of ["null", "[]"]) {
    const dir = tempDir();
    writeFileSync(join(dir, "package.json"), text);
    for (const argv of [["dev", "--clean", "--data-dir", dir], ["logs", "--data-dir", dir], ["build"], ["upgrade", "--dry-run"], ["upgrade", "--force"]]) {
      const { code, stderr } = await cli(dir, ...argv);
      assert.equal(code, 1, `${argv[0]} ${text}`);
      assert.match(stderr, /must hold a JSON object/, `${argv[0]} ${text}: ${stderr}`);
    }
  }
});

test("a package.json saved with a byte order mark builds, checks and signs", async () => {
  const dir = copyFixture();
  const file = join(dir, "package.json");
  writeFileSync(file, BOM + readFileSync(file, "utf8"));
  const result = await check(dir);
  assert.equal(result.ok, true, JSON.stringify(result.errors));
  gitRepo(dir).commit("first");
  const key = join(tempDir(), "signing.key");
  assert.equal((await cli(dir, "keygen", "--key", key)).code, 0);
  const signed = await cli(dir, "sign", "--key", key);
  assert.equal(signed.code, 0, signed.stderr);
  assert.equal(JSON.parse(signed.stdout).name, "@someone/fuyu-hello");
});

test("upgrade keeps the indentation of a package.json saved with a byte order mark", async () => {
  for (const indent of ["    ", "\t"]) {
    const dir = copyFixture();
    const file = join(dir, "package.json");
    const pkg = JSON.parse(readFileSync(file, "utf8"));
    pkg.devDependencies = { ...pkg.devDependencies, "fuyu-plugin": "^2.0.0" };
    writeFileSync(file, `${BOM}${JSON.stringify(pkg, null, indent)}\n`);
    const { code, stdout, stderr } = await cli(dir, "upgrade", "--force");
    assert.equal(code, 0, stderr);
    assert.match(stdout, /devDependencies\.fuyu-plugin/);
    assert.ok(readFileSync(file, "utf8").includes(`\n${indent}"name"`), JSON.stringify(indent));
  }
});

test("commands that need a commit say whether git, the repository or the commit is missing", async (t) => {
  const dir = copyFixture();
  const key = join(tempDir(), "signing.key");
  await cli(dir, "keygen", "--key", key);
  const sign = async () => (await cli(dir, "sign", "--key", key)).stderr;
  assert.match(await sign(), /is not in a git repository/);
  const repo = gitRepo(dir);
  assert.match(await sign(), /has no commit yet/);
  assert.match((await cli(dir, "review", "-", "HEAD")).stderr, /has no commit yet/);
  repo.commit("first");
  assert.match((await cli(dir, "sign", "--key", key, "--commit", "v9")).stderr, /"v9" is not a commit/);
  const path = process.env.PATH;
  t.after(() => (process.env.PATH = path));
  process.env.PATH = tempDir();
  assert.match((await cli(dir, "review", "-", "HEAD")).stderr, /git is not installed or not on PATH/);
  assert.match((await cli(dir, "upgrade")).stderr, /git is not installed or not on PATH/);
});

test("a wrong option value exits with 2 and names the option", async () => {
  const dir = copyFixture();
  writeFileSync(join(dir, "broken.json"), "{ nope");
  const cases = [
    ["shots", "--theme", "blue"],
    ["shots", "--scale", "9"],
    ["shots", "--color", "blurple"],
    ["shots", "--matrix", "--locale", "fr"],
    ["preview", "--theme", "blue"],
    ["icon", "--glyph", "rocket", "--color", "blurple"],
    ["dev", "--once", "--slow-ms", "soon", "--data-dir", dir],
    ["logs", "--lines", "few", "--data-dir", dir],
    ["reload", "--timeout", "soon", "--data-dir", dir],
    ["diag", "--locale", "fr", "--data-dir", dir],
    ["build", "--config", "missing.json"],
    ["build", "--config", "broken.json"],
    ["test", "--config", "broken.json"],
  ];
  for (const argv of cases) {
    const { code, stderr } = await cli(dir, ...argv);
    assert.equal(code, 2, `${argv.join(" ")}: ${stderr}`);
    const flag = argv.findLast((word) => word.startsWith("--") && word !== "--data-dir");
    assert.ok(stderr.includes(flag), `${argv.join(" ")}: ${stderr}`);
  }
});

test("test with a file where the folder goes says how to write it", async () => {
  const dir = copyFixture("hello", (root) => writeFiles(root, { "tests/a.test.ts": "" }));
  const { code, stderr } = await cli(dir, "test", "tests/a.test.ts");
  assert.equal(code, 2);
  assert.match(stderr, /fuyu-plugin test \. tests\/a\.test\.ts/);
});

test("a plugin name is accepted only when Fuyu can name the data folder after it", () => {
  const { pattern, maxLength } = manifestSchema().properties.name;
  const editorAccepts = (name) => new RegExp(pattern).test(name) && name.length <= maxLength;
  for (const name of ["@ann/clock", "@ann/clock.v2", "@ann/a_b-c", `@ann/${"x".repeat(127)}`]) {
    assert.equal(checkPluginName(name, null), null, name);
    assert.ok(pluginDataFolder("data", name), name);
    assert.ok(editorAccepts(name), name);
  }
  for (const name of ["@ann/clock.", "@ann/clo~ck", `@ann/${"x".repeat(129)}`]) {
    assert.equal(checkPluginName(name, null)?.code, "name", name);
    assert.throws(() => pluginDataFolder("data", name), /cannot name a data folder/, name);
    assert.ok(!editorAccepts(name), name);
  }
});
