import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, realpathSync, symlinkSync } from "node:fs";
import { dirname, join, parse } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { TIER, restrictedEntry, withTier } from "../src/host/peer.mjs";
import { config, workspace } from "./workspace.mjs";
import { cleanup, eventually, FILES, launch, MAIN, manifest, window } from "./peer-harness.mjs";

test("only plugins installed by hand and not trusted go to the restricted host", () => {
  assert.equal(restrictedEntry({ id: "a", source: "manual" }), true);
  assert.equal(restrictedEntry({ id: "a", source: "manual", trusted: true }), false);
  assert.equal(restrictedEntry({ id: "a", source: "market" }), false);
  const entries = [{ id: "m", source: "manual" }, { id: "k", source: "market" }, { id: "t", source: "manual", trusted: true }];
  assert.deepEqual(withTier(entries, "all"), entries);
  assert.deepEqual(withTier(entries, "restricted").map((entry) => entry.id), ["m"]);
  assert.deepEqual(withTier(entries, "main").map((entry) => [entry.id, entry[TIER] ?? null]), [["m", "restricted"], ["k", null], ["t", null]]);
});

test("a plugin installed by hand runs in the restricted host, reaches services and windows through the main host, and comes back after the restricted host is killed", async () => {
  const space = workspace(FILES);
  cleanup.push(space.remove);
  const main = launch(space.dir, ["--tier", "main"]);
  const ready = await main.next((message) => message.method === "ready");
  assert.equal(ready.params.tier, "main");
  assert.deepEqual(ready.params.restricted, ["@ann/hand"], "the main host tells Rust which plugins need the restricted host");
  const call = await window(ready.params.windows.port, ready.params.windows.token);
  const handOf = async () => (await call("status")).find((plugin) => plugin.id === "@ann/hand");
  assert.equal((await handOf()).tier, "restricted");
  assert.equal((await call("status")).find((plugin) => plugin.id === "@ann/echo").state, "running");

  const startRestricted = async () => {
    const peer = await main.call("peer.issue");
    const restricted = launch(space.dir, ["--tier", "restricted", "--peer-port", String(peer.port), "--peer-token", peer.token]);
    const up = await restricted.next((message) => message.method === "ready");
    assert.equal(up.params.tier, "restricted");
    assert.deepEqual(up.params.plugins.map((plugin) => plugin.id), ["@ann/hand"], "the restricted host loads only the plugin installed by hand");
    await eventually(async () => (await handOf())?.state === "running", "the plugin to run in the restricted host");
    return restricted;
  };

  const restricted = await startRestricted();
  const report = await call("plugin.call", { plugin: "@ann/hand", method: "report" });
  assert.deepEqual(report, { echoed: { text: "hi", plugin: "@ann/hand" }, secrets: "restricted" });

  restricted.child.kill("SIGKILL");
  await once(restricted.child, "exit");
  await eventually(async () => (await handOf())?.state === "loading", "the main host to notice the restricted host is gone");
  assert.equal((await handOf()).tier, "restricted");
  await assert.rejects(call("plugin.call", { plugin: "@ann/hand", method: "report" }), (error) => error.code === "not-ready");

  await startRestricted();
  assert.equal((await call("plugin.call", { plugin: "@ann/hand", method: "report" })).echoed.text, "hi");
});

test("when Rust reports the restricted host is down, restricted plugins show failed with restricted-host-failed diagnosis until it starts", async () => {
  const space = workspace(FILES);
  cleanup.push(space.remove);
  const main = launch(space.dir, ["--tier", "main"]);
  const ready = await main.next((message) => message.method === "ready");
  const call = await window(ready.params.windows.port, ready.params.windows.token);
  const handOf = async () => (await call("status")).find((plugin) => plugin.id === "@ann/hand");
  assert.equal((await handOf()).state, "loading");

  await main.call("peer.down", { reason: "the plugin host exited (exit code: 1) before it was ready\nError: Access to this API has been restricted (ERR_ACCESS_DENIED)" });
  await eventually(async () => (await handOf())?.state === "failed", "the main host to mark the restricted plugin failed");
  assert.match((await handOf()).error, /ERR_ACCESS_DENIED/);
  const diag = await call("diag", { plugin: "@ann/hand" });
  assert.equal(diag.state, "failed");
  assert.equal(diag.problems[0]?.code, "restricted-host-failed");
  assert.equal(diag.problems[0]?.error, "the plugin host exited (exit code: 1) before it was ready");
  assert.match(diag.problems[0]?.detail ?? "", /ERR_ACCESS_DENIED/);

  const peer = await main.call("peer.issue");
  const restricted = launch(space.dir, ["--tier", "restricted", "--peer-port", String(peer.port), "--peer-token", peer.token]);
  await restricted.next((message) => message.method === "ready");
  await eventually(async () => (await handOf())?.state === "running", "the restricted plugin to recover once the restricted host connects");
  assert.deepEqual((await call("diag", { plugin: "@ann/hand" })).problems, []);
});

test("an unawaited network rejection in one restricted plugin faults only that plugin and keeps sibling restricted plugins running", async () => {
  const space = workspace({
    ...FILES,
    "packages/@ann/bad-fetch/package.json": manifest("@ann/bad-fetch", {}),
    "packages/@ann/bad-fetch/host.mjs": `export function apply() {\n  fetch("http://127.0.0.1:1");\n}\n`,
    "plugins.yml": config([
      { id: '"@ann/echo"', name: "./echo/host.mjs", extra: "  source: dev\n  path: ./echo\n" },
      { id: '"@ann/hand"', name: "./hand.mjs", extra: "  source: manual\n" },
      { id: '"@ann/bad-fetch"', name: "./bad-fetch.mjs", extra: "  source: manual\n" },
    ]),
  });
  cleanup.push(space.remove);
  const main = launch(space.dir, ["--tier", "main"]);
  const ready = await main.next((message) => message.method === "ready");
  const call = await window(ready.params.windows.port, ready.params.windows.token);
  const peer = await main.call("peer.issue");
  const restricted = launch(space.dir, ["--tier", "restricted", "--peer-port", String(peer.port), "--peer-token", peer.token]);
  await restricted.next((message) => message.method === "ready");
  const log = await restricted.next((message) => message.method === "log" && message.params?.plugin === "@ann/bad-fetch");
  assert.match(log.params.text, /unhandled rejection in plugin @ann\/bad-fetch/);
  await eventually(async () => (await call("status")).find((plugin) => plugin.id === "@ann/hand")?.state === "running", "sibling restricted plugin to keep running");
  assert.equal((await call("plugin.call", { plugin: "@ann/hand", method: "report" })).echoed.text, "hi");
});

test("the restricted host runs under Node --permission even when plugins-v3 sits behind a symlink or junction", async () => {
  const outer = workspace({});
  cleanup.push(outer.remove);
  const realBase = join(outer.dir, "real-plugins");
  mkdirSync(realBase, { recursive: true });
  const inner = workspace(FILES);
  cleanup.push(inner.remove);
  const linkDir = join(outer.dir, "linked-plugins");
  symlinkSync(inner.dir, linkDir, "junction");
  mkdirSync(join(linkDir, "data", "@ann", "hand"), { recursive: true });

  const main = launch(linkDir, ["--tier", "main"]);
  const ready = await main.next((message) => message.method === "ready");
  const call = await window(ready.params.windows.port, ready.params.windows.token);
  const peer = await main.call("peer.issue");

  const repoRoot = fileURLToPath(new URL("../../..", import.meta.url));
  const realDir = realpathSync(linkDir);
  const realRepo = realpathSync(repoRoot);
  const flags = new Set([
    "--disallow-code-generation-from-strings",
    "--permission",
    ...(Number(process.versions.node.split(".")[0]) >= 25 ? ["--allow-net"] : []),
    `--allow-fs-read=${repoRoot}`,
    `--allow-fs-read=${realRepo}`,
    `--allow-fs-read=${join(linkDir, "plugins.yml")}`,
    `--allow-fs-read=${join(realDir, "plugins.yml")}`,
    `--allow-fs-read=${join(linkDir, "packages", "@ann", "hand")}`,
    `--allow-fs-read=${join(realDir, "packages", "@ann", "hand")}`,
    `--allow-fs-read=${join(linkDir, "data", "@ann", "hand")}`,
    `--allow-fs-read=${join(realDir, "data", "@ann", "hand")}`,
    `--allow-fs-write=${join(linkDir, "data", "@ann", "hand")}`,
    `--allow-fs-write=${join(realDir, "data", "@ann", "hand")}`,
  ]);
  for (const start of [linkDir, realDir]) {
    let cur = start;
    for (;;) {
      flags.add(`--allow-fs-read=${join(cur, "package.json")}`);
      const parent = dirname(cur);
      if (parent === cur || cur === parse(cur).root) break;
      cur = parent;
    }
  }
  const child = spawn(
    process.execPath,
    [...flags, realpathSync(MAIN), "--dir", realDir, "--tier", "restricted", "--peer-port", String(peer.port)],
    { stdio: ["pipe", "pipe", "pipe"], env: { ...process.env, FUYU_PLUGIN_PEER_TOKEN: peer.token } },
  );
  cleanup.push(() => child.kill("SIGKILL"));
  let stderr = "";
  child.stderr.on("data", (chunk) => (stderr += chunk));
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`restricted --permission host timed out; stderr: ${stderr}`)), 15000);
    createInterface({ input: child.stdout }).on("line", (line) => {
      const msg = JSON.parse(line);
      if (msg.method === "ready") {
        clearTimeout(timer);
        resolve(msg);
      }
    });
    child.once("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`restricted --permission host exited (${code}); stderr: ${stderr}`));
    });
  });
  await eventually(async () => (await call("status")).find((plugin) => plugin.id === "@ann/hand")?.state === "running", "the restricted plugin to run under --permission");
  assert.equal((await call("plugin.call", { plugin: "@ann/hand", method: "report" })).echoed.text, "hi");
});
