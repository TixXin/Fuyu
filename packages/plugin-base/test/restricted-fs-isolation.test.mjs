import assert from "node:assert/strict";
import { mkdirSync, readFileSync, realpathSync, symlinkSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import WebSocket from "ws";
import { PEER_ORIGIN, WINDOW_PROTOCOL } from "@fuyu/plugin-base/protocol";
import { createPluginFsPolicy, isInsideCanonicalRoot, resolveBoundedPath } from "../src/host/fs-guard.mjs";
import { startHost } from "../src/host/kernel.mjs";
import { cleanup, eventually, HOST_ROOT, launch, REPO_ROOT, window } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const manifest = (name, app) => {
  const owner = name.startsWith("@") ? name.slice(1).split("/")[0] : "ann";
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${owner}/plugins`,
    engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.png", categories: ["utilities"], host: "host.mjs", ...app },
  });
};

function singlePluginNodeArgs(dir, id) {
  const major = Number(process.versions.node.split(".")[0]);
  const pkg = join(dir, "packages", ...id.split("/"));
  const data = join(dir, "data", ...id.split("/"));
  const flags = [
    "--permission",
    `--allow-fs-read=${HOST_ROOT}`,
    ...(REPO_ROOT === HOST_ROOT ? [] : [`--allow-fs-read=${REPO_ROOT}`]),
    `--allow-fs-read=${join(dir, "plugins.yml")}`,
    `--allow-fs-read=${pkg}`,
    `--allow-fs-read=${data}`,
    `--allow-fs-write=${data}`,
  ];
  for (let current = dir; ; ) {
    flags.push(`--allow-fs-read=${join(current, "package.json")}`);
    const parent = dirname(current);
    if (parent === current) break;
    current = parent;
  }
  if (major >= 25) flags.push("--allow-net");
  return flags;
}

test("resolveBoundedPath and createPluginFsPolicy handle symlinks, dangling symlinks, .., case, Windows 8.3 short paths, and fail closed on unknown paths", () => {
  const space = workspace({
    "packages/@ann/alpha/package.json": manifest("@ann/alpha", {}),
    "packages/@bob/beta/package.json": manifest("@bob/beta", {}),
  });
  cleanup.push(space.remove);
  const root = realpathSync(space.dir);
  const alphaData = join(root, "data", "@ann", "alpha");
  const alphaSibling = join(root, "data", "@ann", "alpha-evil");
  const betaData = join(root, "data", "@bob", "beta");
  mkdirSync(join(alphaData, "sub"), { recursive: true });
  mkdirSync(alphaSibling, { recursive: true });
  mkdirSync(join(betaData, "nested"), { recursive: true });
  writeFileSync(join(betaData, "secret.txt"), "top-secret");

  symlinkSync(betaData, join(alphaData, "link-to-beta"), "junction");
  symlinkSync(join(betaData, "nested"), join(alphaData, "link-to-nested"), "junction");
  symlinkSync(join(betaData, "not-yet-created.txt"), join(alphaData, "dangling-to-beta"));
  symlinkSync(join(alphaData, "loop-b"), join(alphaData, "loop-a"));
  symlinkSync(join(alphaData, "loop-a"), join(alphaData, "loop-b"));

  const policy = createPluginFsPolicy({
    dir: root,
    hostRoots: [HOST_ROOT],
    caseInsensitive: true,
    rejectShortNames: true,
  });

  const okFile = policy.checkWrite("@ann/alpha", join(alphaData, "sub", "new-state.json"));
  assert.equal(isInsideCanonicalRoot(okFile, alphaData, { caseInsensitive: true }), true);

  assert.throws(() => policy.checkWrite("@ann/alpha", join(betaData, "pwn.txt")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkRead("@ann/alpha", join(betaData, "secret.txt")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkRead("@ann/alpha", join(root, "packages", "@bob", "beta", "package.json")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkWrite("@ann/alpha", join(alphaData, "..", "..", "@bob", "beta", "pwn.txt")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkWrite("@ann/alpha", join(alphaData, "..", "alpha-evil", "pwn.txt")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkWrite("@ann/alpha", join(alphaSibling, "pwn.txt")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkWrite("@ann/alpha", join(alphaData, "link-to-beta", "pwn.txt")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkRead("@ann/alpha", join(alphaData, "link-to-beta", "secret.txt")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkWrite("@ann/alpha", `${alphaData}/link-to-nested/../pwn-via-sym-dotdot.txt`), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkWrite("@ann/alpha", join(alphaData, "dangling-to-beta")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkWrite("@ann/alpha", join(alphaData, "loop-a", "x.txt")), (err) => err.code === "ERR_ACCESS_DENIED");

  const upperBeta = join(root, "DATA", "@BOB", "BETA", "pwn.txt");
  assert.throws(() => policy.checkWrite("@ann/alpha", upperBeta), (err) => err.code === "ERR_ACCESS_DENIED");
  const upperSibling = join(root, "DATA", "@ANN", "ALPHA-EVIL", "pwn.txt");
  assert.throws(() => policy.checkWrite("@ann/alpha", upperSibling), (err) => err.code === "ERR_ACCESS_DENIED");

  assert.throws(() => policy.checkWrite("@ann/alpha", join(alphaData, "SHORT~1", "new.txt")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkWrite("@ann/alpha", join(alphaData, "FILENA~2.TXT")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkWrite("@ann/alpha", join(alphaData, "trailing.")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkWrite("@ann/alpha", join(alphaData, "trailing ")), (err) => err.code === "ERR_ACCESS_DENIED");

  const fakeWinOps = {
    lstatSync(p) {
      if (p === "C:\\Users\\TIXXIN~1\\data\\@BOB~1\\BETA~1" || p === "C:\\Users\\tixxin\\data\\@ann\\alpha") {
        return { isSymbolicLink: () => false };
      }
      throw Object.assign(new Error("ENOENT"), { code: "ENOENT" });
    },
    readlinkSync() {
      throw Object.assign(new Error("EINVAL"), { code: "EINVAL" });
    },
    realpathNative(p) {
      if (p === "C:\\Users\\TIXXIN~1\\data\\@BOB~1\\BETA~1") return "C:\\Users\\tixxin\\data\\@bob\\beta";
      if (p === "C:\\Users\\tixxin\\data") return "C:\\Users\\tixxin\\data";
      if (p === "C:\\Users\\tixxin\\data\\@ann\\alpha") return "C:\\Users\\tixxin\\data\\@ann\\alpha";
      throw Object.assign(new Error("ENOENT"), { code: "ENOENT" });
    },
  };
  const winPolicy = createPluginFsPolicy({
    dir: "C:\\Users\\tixxin",
    dataRoot: "C:\\Users\\tixxin\\data",
    platform: "win32",
    caseInsensitive: true,
    rejectShortNames: true,
    fsOps: fakeWinOps,
  });
  assert.throws(
    () => winPolicy.checkWrite("@ann/alpha", "C:\\Users\\TIXXIN~1\\data\\@BOB~1\\BETA~1\\steal.json", "C:\\Users\\tixxin"),
    (err) => err.code === "ERR_ACCESS_DENIED",
  );
  assert.throws(
    () => winPolicy.checkWrite("@ann/alpha", "\\\\.\\PhysicalDrive0", "C:\\Users\\tixxin"),
    (err) => err.code === "ERR_ACCESS_DENIED",
  );
  assert.throws(
    () => winPolicy.checkWrite("@ann/alpha", "C:\\Users\\tixxin\\data\\@ann\\alpha\\ok.txt:hidden", "C:\\Users\\tixxin"),
    (err) => err.code === "ERR_ACCESS_DENIED",
  );

  for (const invalid of ["", null, 42, {}, new URL("https://example.com/a"), `${alphaData}\0evil`, "relative.txt"]) {
    assert.throws(
      () => resolveBoundedPath(invalid, { cwd: "", rejectShortNames: true }),
      (err) => err.code === "ERR_ACCESS_DENIED",
    );
  }
  assert.throws(() => policy.checkWrite(null, join(alphaData, "a.txt")), (err) => err.code === "ERR_ACCESS_DENIED");
  assert.throws(() => policy.checkWrite("host", join(alphaData, "a.txt")), (err) => err.code === "ERR_ACCESS_DENIED");
  const missingRootPolicy = createPluginFsPolicy({ dir: join(root, "does-not-exist") });
  assert.throws(() => missingRootPolicy.checkWrite("@ann/alpha", join(alphaData, "a.txt")), (err) => err.code === "ERR_ACCESS_DENIED");
});

test("in-process restricted startHost blocks plugin A from reading or writing plugin B data even via symlinks or fs/promises", async () => {
  const space = workspace({
    "packages/@ann/alpha/package.json": manifest("@ann/alpha", { client: { settings: "host.mjs" } }),
    "packages/@ann/alpha/host.mjs": [
      'import fs from "node:fs";',
      'import fsp from "node:fs/promises";',
      'import { join } from "node:path";',
      'export const inject = ["clients"];',
      "export function apply(ctx) {",
      '  ctx.clients.handle("probe", async ({ betaDir }) => {',
      '    fs.writeFileSync(join(ctx.dataDir, "mine.txt"), "alpha-ok");',
      "    const codes = {};",
      "    const trySync = (key, fn) => { try { fn(); codes[key] = 'ALLOWED'; } catch (e) { codes[key] = e.code; } };",
      "    trySync('writeBetaDirect', () => fs.writeFileSync(join(betaDir, 'pwn.txt'), 'x'));",
      "    trySync('readBetaDirect', () => fs.readFileSync(join(betaDir, 'secret.txt'), 'utf8'));",
      "    trySync('writeViaDotDot', () => fs.writeFileSync(join(ctx.dataDir, '..', '..', '@bob', 'beta', 'pwn2.txt'), 'x'));",
      "    trySync('writeViaSymlink', () => fs.writeFileSync(join(ctx.dataDir, 'pre-link', 'pwn3.txt'), 'x'));",
      "    trySync('writeDanglingSymlink', () => fs.writeFileSync(join(ctx.dataDir, 'dangling-link'), 'x'));",
      "    trySync('makeEscapeSymlink', () => fs.symlinkSync(betaDir, join(ctx.dataDir, 'made-link')));",
      "    try { await fsp.writeFile(join(betaDir, 'async-pwn.txt'), 'x'); codes.asyncWriteBeta = 'ALLOWED'; } catch (e) { codes.asyncWriteBeta = e.code; }",
      "    return { own: fs.readFileSync(join(ctx.dataDir, 'mine.txt'), 'utf8'), codes };",
      "  });",
      "}",
    ].join("\n"),
    "packages/@bob/beta/package.json": manifest("@bob/beta", {}),
    "packages/@bob/beta/host.mjs": "export function apply() {}\n",
    "plugins.yml": config([
      { id: '"@ann/alpha"', name: "./alpha.mjs", extra: "  source: manual\n" },
      { id: '"@bob/beta"', name: "./beta.mjs", extra: "  source: manual\n" },
    ]),
  });
  cleanup.push(space.remove);
  const canonDir = realpathSync(space.dir);
  const alphaData = join(canonDir, "data", "@ann", "alpha");
  const betaData = join(canonDir, "data", "@bob", "beta");
  mkdirSync(alphaData, { recursive: true });
  mkdirSync(betaData, { recursive: true });
  writeFileSync(join(betaData, "secret.txt"), "beta-only");
  symlinkSync(betaData, join(alphaData, "pre-link"), "junction");
  symlinkSync(join(betaData, "dangling-target.txt"), join(alphaData, "dangling-link"));

  const host = await startHost({ dir: canonDir, tier: "restricted" });
  cleanup.push(() => host.stop());
  await host.settle();

  const res = await host.ctx.clients.call("@ann/alpha", "probe", { betaDir: betaData }, "settings");
  assert.equal(res.own, "alpha-ok");
  assert.deepEqual(res.codes, {
    writeBetaDirect: "ERR_ACCESS_DENIED",
    readBetaDirect: "ERR_ACCESS_DENIED",
    writeViaDotDot: "ERR_ACCESS_DENIED",
    writeViaSymlink: "ERR_ACCESS_DENIED",
    writeDanglingSymlink: "ERR_ACCESS_DENIED",
    makeEscapeSymlink: "ERR_ACCESS_DENIED",
    asyncWriteBeta: "ERR_ACCESS_DENIED",
  });
  assert.equal(readFileSync(join(betaData, "secret.txt"), "utf8"), "beta-only");
});

test("separate --permission --plugin restricted processes isolate fs writes and plugin-scoped peer tokens forbid impersonation", async () => {
  const space = workspace({
    "echo/package.json": manifest("@ann/echo", { provides: ["ann.echo/v1"] }),
    "echo/host.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const echoV1 = defineService("ann.echo/v1", { methods: { who: true }, events: {} });',
      "export function apply(ctx) {",
      "  ctx.services.provide(echoV1, { who: (_p, caller) => ({ caller: caller.plugin }) });",
      "}",
    ].join("\n"),
    "packages/@ann/alpha/package.json": manifest("@ann/alpha", { client: { settings: "host.mjs" } }),
    "packages/@ann/alpha/host.mjs": [
      'import fs from "node:fs";',
      'import { join } from "node:path";',
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const echoV1 = defineService("ann.echo/v1", { methods: { who: true }, events: {} });',
      'export const inject = ["clients"];',
      "export function apply(ctx) {",
      '  ctx.clients.handle("check", async ({ betaData }) => {',
      '    fs.writeFileSync(join(ctx.dataDir, "alpha.txt"), "ok");',
      "    let writeBeta = 'ALLOWED';",
      "    try { fs.writeFileSync(join(betaData, 'evil.txt'), 'no'); } catch (e) { writeBeta = e.code; }",
      "    const echo = await ctx.services.get(echoV1).who({});",
      "    return { writeBeta, caller: echo.caller };",
      "  });",
      "}",
    ].join("\n"),
    "packages/@bob/beta/package.json": manifest("@bob/beta", { client: { settings: "host.mjs" } }),
    "packages/@bob/beta/host.mjs": [
      'import fs from "node:fs";',
      'import { join } from "node:path";',
      'export const inject = ["clients"];',
      "export function apply(ctx) {",
      '  ctx.clients.handle("readOwn", () => {',
      '    fs.writeFileSync(join(ctx.dataDir, "beta.txt"), "beta-ok");',
      '    return fs.readFileSync(join(ctx.dataDir, "beta.txt"), "utf8");',
      "  });",
      "}",
    ].join("\n"),
    "plugins.yml": config([
      { id: '"@ann/echo"', name: "./echo/host.mjs", extra: "  source: dev\n  path: ./echo\n" },
      { id: '"@ann/alpha"', name: "./alpha.mjs", extra: "  source: manual\n" },
      { id: '"@bob/beta"', name: "./beta.mjs", extra: "  source: manual\n" },
    ]),
  });
  cleanup.push(space.remove);
  const canonDir = realpathSync(space.dir);
  const alphaData = join(canonDir, "data", "@ann", "alpha");
  const betaData = join(canonDir, "data", "@bob", "beta");
  mkdirSync(alphaData, { recursive: true });
  mkdirSync(betaData, { recursive: true });

  const main = launch(canonDir, ["--tier", "main"]);
  const ready = await main.next((m) => m.method === "ready");
  const win = await window(ready.params.windows.port, ready.params.windows.token);

  const peerAlpha = await main.call("peer.issue", { plugin: "@ann/alpha" });
  const peerBeta = await main.call("peer.issue", { plugin: "@bob/beta" });
  assert.notEqual(peerAlpha.token, peerBeta.token);

  const procAlpha = launch(
    canonDir,
    ["--tier", "restricted", "--plugin", "@ann/alpha", "--peer-port", String(peerAlpha.port), "--peer-token", peerAlpha.token],
    singlePluginNodeArgs(canonDir, "@ann/alpha"),
  );
  const procBeta = launch(
    canonDir,
    ["--tier", "restricted", "--plugin", "@bob/beta", "--peer-port", String(peerBeta.port), "--peer-token", peerBeta.token],
    singlePluginNodeArgs(canonDir, "@bob/beta"),
  );
  const upAlpha = await procAlpha.next((m) => m.method === "ready" || m.method === "fatal");
  const upBeta = await procBeta.next((m) => m.method === "ready" || m.method === "fatal");
  assert.equal(upAlpha.method, "ready", JSON.stringify(upAlpha));
  assert.equal(upBeta.method, "ready", JSON.stringify(upBeta));
  assert.deepEqual(upAlpha.params.plugins.map((p) => p.id), ["@ann/alpha"]);
  assert.deepEqual(upBeta.params.plugins.map((p) => p.id), ["@bob/beta"]);

  await eventually(async () => {
    const list = await win("status");
    return list.find((p) => p.id === "@ann/alpha")?.state === "running" && list.find((p) => p.id === "@bob/beta")?.state === "running";
  }, "both per-plugin restricted processes to report running");

  const alphaRes = await win("plugin.call", { plugin: "@ann/alpha", method: "check", params: { betaData } });
  assert.deepEqual(alphaRes, { writeBeta: "ERR_ACCESS_DENIED", caller: "@ann/alpha" });
  assert.equal(await win("plugin.call", { plugin: "@bob/beta", method: "readOwn" }), "beta-ok");

  const spoofToken = (await main.call("peer.issue", { plugin: "@ann/alpha" })).token;
  const rawWs = new WebSocket(`ws://127.0.0.1:${peerAlpha.port}`, { origin: PEER_ORIGIN });
  cleanup.push(() => rawWs.close());
  await new Promise((resolve, reject) => {
    rawWs.once("error", reject);
    rawWs.on("message", (raw) => {
      const msg = JSON.parse(String(raw));
      if (msg.type === "welcome") resolve();
    });
    rawWs.once("open", () => rawWs.send(JSON.stringify({ type: "hello", token: spoofToken, protocol: WINDOW_PROTOCOL, window: "peer" })));
  });
  const callSpoof = (id, method, params) =>
    new Promise((resolve) => {
      const onMsg = (raw) => {
        const msg = JSON.parse(String(raw));
        if (msg.type === "result" && msg.id === id) {
          rawWs.off("message", onMsg);
          resolve(msg);
        }
      };
      rawWs.on("message", onMsg);
      rawWs.send(JSON.stringify({ type: "call", id, method, params }));
    });
  const spoofCall = await callSpoof(1, "service.call", { service: "ann.echo/v1", method: "who", params: {}, plugin: "@bob/beta" });
  assert.equal(spoofCall.error?.code, "forbidden");
  const spoofState = await callSpoof(2, "peer.state", { plugins: [{ id: "@bob/beta", state: "failed", error: "spoofed" }] });
  assert.equal(spoofState.error?.code, "forbidden");

  await main.call("peer.down", { plugin: "@ann/alpha", reason: "alpha crashed" });
  await eventually(async () => (await win("status")).find((p) => p.id === "@ann/alpha")?.state === "failed", "alpha only to fail");
  assert.equal((await win("status")).find((p) => p.id === "@bob/beta")?.state, "running", "beta remains running when alpha fails");
});
