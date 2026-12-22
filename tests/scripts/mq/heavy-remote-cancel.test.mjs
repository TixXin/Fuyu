import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { run } from "../../../scripts/heavy/heavy.mjs";
import { deadline } from "./pwsh.mjs";

const HEAVY = fileURLToPath(new URL("../../../scripts/heavy/heavy.mjs", import.meta.url));
const skip = process.platform === "win32" && "the Windows runner never sends jobs on, and has no POSIX signals";

const FAKE_SSH = `#!/usr/bin/env node
const fs = require("node:fs");
const path = require("node:path");
const dir = process.env.FAKE_DIR;
const note = (line) => fs.appendFileSync(path.join(dir, "log"), line + "\\n");
const encoded = /FromBase64String\\('([^']+)'\\)/.exec(process.argv.at(-1))[1];
const first = Buffer.from(encoded, "base64").toString("utf8").split("\\n")[0];
const step = JSON.parse(first.slice(first.indexOf("'") + 1, -1).replace(/''/g, "'")).step;
const later = (name, then) => setTimeout(then, Number(process.env[name] || 0));
const count = path.join(dir, "refused-" + step);
const refused = fs.existsSync(count) ? Number(fs.readFileSync(count, "utf8")) : 0;
const limit = Number(process.env["FAKE_REFUSE_" + step.toUpperCase()] || 0);
note(step);
if (refused < limit) {
  fs.writeFileSync(count, String(refused + 1));
  if (process.env.FAKE_LAUNCH_THEN_DROP && step === "start") note("launched");
  note(step + "-refused:" + /(\\d)-%n/.exec(process.argv.join(" "))?.[1]);
  process.stderr.write("mux_client_request_session: session request failed: Session open refused by peer\\nConnection reset by 100.64.0.1 port 22\\n");
  process.exit(255);
}
if (step === "start") later("FAKE_START_MS", () => { note("start-done"); process.exit(Number(process.env.FAKE_START_CODE || 0)); });
if (step === "follow") {
  const hold = Number(process.env.FAKE_HOLD_STDERR_MS || 0);
  if (hold) {
    require("node:child_process").spawn(process.execPath, ["-e", "setTimeout(() => {}, " + hold + ")"], { detached: true, stdio: ["ignore", "ignore", "inherit"] }).unref();
    setTimeout(() => {}, hold);
  } else setTimeout(() => process.exit(0), 200);
}
if (step === "status") {
  const done = fs.existsSync(path.join(dir, "finish"));
  console.log(JSON.stringify({ done, code: done ? 0 : null, started: true, alive: !done }));
}
if (step === "cancel") later("FAKE_CANCEL_MS", () => { note("cancel-done"); fs.writeFileSync(path.join(dir, "finish"), ""); });
`;

const FAKE_SCP = `#!/usr/bin/env node
const fs = require("node:fs");
fs.appendFileSync(process.env.FAKE_DIR + "/log", "scp\\n");
setTimeout(() => {}, Number(process.env.FAKE_SCP_MS || 0));
`;

function setUp(extra = {}) {
  const dir = mkdtempSync(path.join(process.platform === "win32" ? tmpdir() : "/tmp", "heavy-cancel-"));
  const bin = path.join(dir, "bin");
  const repo = path.join(dir, "repo");
  mkdirSync(bin);
  for (const [name, text] of [["ssh", FAKE_SSH], ["scp", FAKE_SCP]]) {
    writeFileSync(path.join(bin, name), text);
    chmodSync(path.join(bin, name), 0o755);
  }
  execFileSync("git", ["init", "-q", repo]);
  execFileSync("git", ["-C", repo, "remote", "add", "origin", "https://example.invalid/x.git"]);
  const config = path.join(dir, "remote.json");
  writeFileSync(config, JSON.stringify({ host: "winrel" }));
  const env = {
    ...process.env,
    PATH: `${bin}${path.delimiter}${process.env.PATH}`,
    HOME: dir,
    FAKE_DIR: dir,
    FUYU_HEAVY: "",
    FUYU_HEAVY_DIR: dir,
    FUYU_HEAVY_REMOTE: "",
    FUYU_HEAVY_REMOTE_CONFIG: config,
    FUYU_HEAVY_SHA: "a".repeat(40),
    ...extra,
  };
  const lines = () => (existsSync(path.join(dir, "log")) ? readFileSync(path.join(dir, "log"), "utf8").split("\n").filter(Boolean) : []);
  let output = "";
  let child = null;
  let exited = null;
  const launch = (file, args) => {
    child = spawn(file, args, { cwd: repo, env, detached: true, stdio: ["ignore", "pipe", "pipe"] });
    for (const stream of [child.stdout, child.stderr]) stream.on("data", (chunk) => (output += chunk));
    exited = new Promise((resolve) => child.on("exit", (code, signal) => resolve({ code, signal })));
    return child;
  };
  const heavy = () => launch(process.execPath, [HEAVY, "--", "cargo", "build"]);
  const inShell = () => launch("/bin/sh", ["-c", '"$0" "$1" -- cargo build; true', process.execPath, HEAVY]);
  const seen = async (line, done = () => lines().includes(line)) => {
    const by = deadline(25_000, `"${line}" never happened, log: ${lines().join(",")}; output: ${output}`);
    while (!done()) {
      by();
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  };
  const cleanUp = async () => {
    writeFileSync(path.join(dir, "finish"), "");
    await new Promise((resolve) => setTimeout(resolve, 800));
    try {
      process.kill(-child.pid, "SIGKILL");
    } catch {}
    rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  };
  const finish = () => writeFileSync(path.join(dir, "finish"), "");
  return { heavy, inShell, seen, lines, finish, cleanUp, output: () => output, exited: () => exited };
}

async function cancels(extra, start, at, stop) {
  const job = setUp(extra);
  try {
    const child = job[start]();
    await job.seen(at);
    await stop(child);
    await job.seen("cancel-done");
  } finally {
    await job.cleanUp();
  }
}

for (const signal of ["SIGTERM", "SIGINT", "SIGKILL"]) {
  test(`${signal} to the heavy process alone cancels the remote job`, { skip }, async () => {
    await cancels({}, "heavy", "status", (child) => child.kill(signal));
  });
}

test("cancel goes out even while a shared connection still holds the stopped follow's stderr", { skip }, async () => {
  await cancels({ FAKE_HOLD_STDERR_MS: "40000" }, "heavy", "follow", (child) => child.kill("SIGTERM"));
});

test("a killed outer shell cancels the remote job, though the heavy process itself lives on", { skip }, async () => {
  await cancels({}, "inShell", "status", (child) => child.kill("SIGKILL"));
});

test("a signal that arrives while the remote job is still being started cancels it", { skip }, async () => {
  await cancels({ FAKE_START_MS: "1500" }, "heavy", "start", (child) => child.kill("SIGTERM"));
});

test("a second Ctrl-C does not cut the cancel off", { skip }, async () => {
  await cancels({ FAKE_CANCEL_MS: "1500" }, "heavy", "status", async (child) => {
    process.kill(-child.pid, "SIGINT");
    await new Promise((resolve) => setTimeout(resolve, 500));
    try {
      process.kill(-child.pid, "SIGINT");
    } catch {}
  });
});

test("nothing is started when the outer shell is gone before the upload ends", { skip }, async () => {
  const job = setUp({ FAKE_SCP_MS: "1500" });
  try {
    const child = job.inShell();
    await job.seen("scp");
    child.kill("SIGKILL");
    await new Promise((resolve) => setTimeout(resolve, 3000));
    assert.deepEqual(job.lines(), ["scp"]);
  } finally {
    await job.cleanUp();
  }
});

test("a job that runs to its end returns its code and is not cancelled", { skip }, async () => {
  const job = setUp();
  try {
    job.heavy();
    await job.seen("status");
    job.finish();
    assert.deepEqual(await job.exited(), { code: 0, signal: null });
    assert.equal(job.lines().includes("cancel"), false);
  } finally {
    await job.cleanUp();
  }
});

test("a job that cannot be started on the remote fails as unreachable and says why", { skip }, async () => {
  const job = setUp({ FAKE_START_CODE: "1" });
  try {
    job.heavy();
    assert.deepEqual(await job.exited(), { code: 75, signal: null });
    assert.match(job.output(), /上启动不了任务/);
    assert.equal(job.lines().includes("status"), false);
  } finally {
    await job.cleanUp();
  }
});

const channels = (lines, step) => lines.filter((line) => line.startsWith(`${step}-refused:`)).map((line) => line.split(":")[1]);

test("refused connections at any step are retried on other shared connections, and the job runs once", { skip }, async () => {
  const job = setUp({ FAKE_REFUSE_START: "2", FAKE_REFUSE_FOLLOW: "1", FAKE_REFUSE_STATUS: "1", FAKE_LAUNCH_THEN_DROP: "1" });
  try {
    job.heavy();
    await job.seen("a second status", () => job.lines().filter((line) => line === "status").length >= 2);
    job.finish();
    assert.deepEqual(await job.exited(), { code: 0, signal: null });
    const tried = channels(job.lines(), "start");
    assert.equal(tried.length, 2);
    assert.equal(new Set(tried).size, 2);
    assert.equal(job.lines().includes("cancel"), false);
    assert.doesNotMatch(job.output(), /启动不了/);
  } finally {
    await job.cleanUp();
  }
});

test("a cancel that is refused is sent again until it arrives", { skip }, async () => {
  await cancels({ FAKE_REFUSE_CANCEL: "3" }, "heavy", "status", (child) => child.kill("SIGTERM"));
});

const times = (lines, step) => lines.filter((line) => line === step).length;

test("a start that fails tries the cancel once and fails at once", { skip }, async () => {
  const job = setUp({ FAKE_START_CODE: "1", FAKE_REFUSE_CANCEL: "99" });
  try {
    const began = Date.now();
    job.heavy();
    assert.deepEqual(await job.exited(), { code: 75, signal: null });
    assert.ok(Date.now() - began < 15_000);
    assert.equal(times(job.lines(), "cancel"), 1);
    assert.match(job.output(), /取消也没送到/);
  } finally {
    await job.cleanUp();
  }
});

test("more signals do not cut the wait between cancel attempts short", { skip }, async () => {
  const job = setUp({ FAKE_REFUSE_CANCEL: "1" });
  try {
    const child = job.heavy();
    await job.seen("status");
    process.kill(-child.pid, "SIGINT");
    await job.seen("a refused cancel", () => job.lines().some((line) => line.startsWith("cancel-refused")));
    await new Promise((resolve) => setTimeout(resolve, 200));
    for (let repeat = 0; repeat < 3; repeat += 1) {
      process.kill(-child.pid, "SIGINT");
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    assert.equal(times(job.lines(), "cancel"), 1);
    await job.seen("cancel-done");
  } finally {
    await job.cleanUp();
  }
});

test("--help prints the usage and queues nothing", () => {
  for (const argv of [["--help"], ["-h"], ["--label", "x", "--help", "--", "cargo", "test"]]) {
    const logs = [];
    const touched = () => assert.fail("nothing runs for --help");
    assert.equal(run(argv, {}, { log: (line) => logs.push(line), remote: touched, spawn: touched, hostOf: touched, afterJob: touched }), 0);
    assert.match(logs.join("\n"), /用法：pnpm heavy/);
  }
});
