import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { sleep, workspace } from "./workspace.mjs";

const child = fileURLToPath(new URL("./host-child.mjs", import.meta.url));
const MAIN = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
const HAS_DISABLE_SIGUSR1 = process.allowedNodeEnvironmentFlags.has("--disable-sigusr1");
const HAS_PERMISSION_AUDIT = process.allowedNodeEnvironmentFlags.has("--permission-audit");

function run(flags) {
  const result = spawnSync(process.execPath, [...flags, child], { encoding: "utf8", timeout: 30000 });
  assert.equal(result.status, 0, result.stderr);
  return JSON.parse(result.stdout);
}

test("the host runs with code generation from strings disallowed, as the release host does", () => {
  const { codegen, status, live } = run(["--disallow-code-generation-from-strings"]);
  assert.equal(codegen, "blocked");
  assert.deepEqual(status.map((entry) => [entry.id, entry.state]), [["user", "running"], ["counter", "running"]]);
  assert.equal(live, 0, "stopping the host ran every cleanup");
});

test("the host loads plugins without --expose-internals, which only hot reload needs", () => {
  const { status } = run([]);
  assert.ok(status.every((entry) => entry.state === "running"));
});

test("a host started with --disable-sigusr1 ignores external debug signals on Unix and _debugProcess on Windows", { skip: !HAS_DISABLE_SIGUSR1 && "this Node has no --disable-sigusr1" }, async () => {
  const space = workspace({ "plugins.yml": "[]\n" });
  const nodeFlags = ["--disallow-code-generation-from-strings", "--disable-sigusr1", ...(HAS_PERMISSION_AUDIT ? ["--permission-audit"] : [])];
  const proc = spawn(process.execPath, [...nodeFlags, MAIN, "--dir", space.dir, "--tier", "main"], { stdio: ["pipe", "pipe", "pipe"] });
  let stderr = "";
  proc.stderr.on("data", (chunk) => (stderr += chunk));
  const pending = new Map();
  let nextId = 1;
  let readyResolve;
  const ready = new Promise((resolve) => (readyResolve = resolve));
  createInterface({ input: proc.stdout }).on("line", (line) => {
    const msg = JSON.parse(line);
    if (msg.method === "ready") readyResolve(msg.params);
    const waiter = msg.id === undefined ? null : pending.get(msg.id);
    if (!waiter) return;
    pending.delete(msg.id);
    if (msg.error) waiter.reject(new Error(msg.error.message));
    else waiter.resolve(msg.result);
  });
  const call = (method, params = null) =>
    new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      proc.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    });
  try {
    const info = await ready;
    assert.ok(Number.isInteger(info.pid));
    if (process.platform === "win32") {
      assert.throws(() => process._debugProcess(info.pid));
    } else {
      process.kill(info.pid, "SIGUSR1");
    }
    await sleep(300);
    const pong = await call("ping", { probe: "sigusr1" });
    assert.deepEqual(pong.echo, { probe: "sigusr1" });
    assert.doesNotMatch(stderr, /Debugger listening on/i, `inspector must not open; stderr: ${stderr}`);
    await call("stop");
    const exit = await new Promise((resolve) => proc.once("close", (code, signal) => resolve({ code, signal })));
    assert.equal(exit.code, 0, stderr);
  } finally {
    if (proc.exitCode === null && proc.signalCode === null) proc.kill("SIGKILL");
    await space.remove();
  }
});
