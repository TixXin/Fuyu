import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { assertPwshStarts, deadline, probePwsh, PWSH } from "./pwsh.mjs";

const LOCK = fileURLToPath(new URL("../../../scripts/heavy/remote-lock.ps1", import.meta.url));
const skip = PWSH.skip;

const DRIVER = `param([string]$Lock, [string]$Mode, [string]$Dir, [int]$Count = 3, [int]$Rounds = 1, [int]$IntervalMs = 50, [string]$Release = "")
$ErrorActionPreference = "Stop"
. $Lock
function Invoke-IoRetry([scriptblock]$Action) {
  for ($attempt = 0; $attempt -lt 20; $attempt += 1) {
    try {
      return & $Action
    } catch [IO.IOException] {
      if ($attempt -eq 19) { throw }
      Start-Sleep -Milliseconds 25
    }
  }
}
if ($Mode -eq "race") {
  Invoke-IoRetry { Set-Content -Path (Join-Path $Dir "ready-$PID") -Value "" } | Out-Null
  $go = Join-Path $Dir "go"
  while (-not (Test-Path $go)) { Start-Sleep -Milliseconds 20 }
  $t0 = [long]((Invoke-IoRetry { [IO.File]::ReadAllText($go) }).Trim())
  $kept = @()
  $rows = foreach ($r in 0..($Rounds - 1)) {
    $target = $t0 + [long]$r * $IntervalMs * 10000
    while ($true) {
      $remaining = $target - [DateTime]::UtcNow.Ticks
      if ($remaining -le 0) { break }
      if ($remaining -gt 50000) { [Threading.Thread]::Sleep(1) }
    }
    $taken = Enter-Checkout (Join-Path $Dir "r-$r") $Count
    $kept += $taken
    "$r $($taken.n)"
  }
  $rowsPath = Join-Path $Dir "rows-$PID"
  Invoke-IoRetry { Set-Content -Path $rowsPath -Value $rows } | Out-Null
  Invoke-IoRetry { Rename-Item -Path $rowsPath -NewName "result-$PID" } | Out-Null
  while (-not (Test-Path (Join-Path $Dir "stop"))) { Start-Sleep -Milliseconds 20 }
  foreach ($item in $kept) { $item.held.Dispose() }
  exit 0
}
$pass = if ($Release) { Open-ReleasePass $Dir $Release } else { $null }
$taken = Enter-Checkout $Dir $Count "wt" ([bool]$pass)
[Console]::Out.WriteLine("taken $($taken.n)")
[void][Console]::In.ReadLine()
Exit-Checkout $Dir $taken
`;

function setUp() {
  assertPwshStarts(assert);
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-remote-lock-"));
  const driver = path.join(dir, "driver.ps1");
  writeFileSync(driver, DRIVER, "utf8");
  const locks = path.join(dir, "locks");
  mkdirSync(locks);
  const started = [];
  const closed = [];
  const start = (...args) => {
    const child = spawn("pwsh", ["-NoProfile", "-NonInteractive", "-File", driver, "-Lock", LOCK, ...args.map(String)], { stdio: ["pipe", "pipe", "pipe"] });
    child.stderrText = "";
    child.stderr.on("data", (chunk) => {
      child.stderrText += chunk;
    });
    closed.push(new Promise((resolve) => child.on("close", resolve)));
    started.push(child);
    return child;
  };
  const cleanUp = async () => {
    for (const child of started) if (child.exitCode === null) child.kill();
    await Promise.all(closed);
    rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  };
  return { dir, locks, start, cleanUp };
}

function take(start, locks, count, release = null) {
  const child = start("-Mode", "take", "-Dir", locks, "-Count", count, ...(release ? ["-Release", release] : []));
  const exited = new Promise((resolve) => child.on("close", resolve));
  const slot = new Promise((resolve, reject) => {
    let text = "";
    const stuck = setTimeout(() => reject(new Error("the job is still waiting for a checkout after 20 seconds")), 20_000);
    child.stdout.on("data", (chunk) => {
      text += chunk;
      const found = /taken (\d+)/.exec(text);
      if (!found) return;
      clearTimeout(stuck);
      resolve(Number(found[1]));
    });
    child.on("close", (code) => {
      clearTimeout(stuck);
      reject(new Error(`the job left with ${code} before taking a checkout: ${child.stderrText.trim()}`));
    });
  });
  return { slot, exited, finish: () => (child.stdin.end("\n"), exited), kill: () => (child.kill(), exited) };
}

function mark(locks, n, pid, files = ["pid"]) {
  const marker = path.join(locks, `wt-${n}`);
  mkdirSync(marker);
  for (const name of files) writeFileSync(path.join(marker, name), name === "pid" ? `${pid}\n` : "");
  return marker;
}

function deadPid() {
  const gone = spawnSync(process.execPath, ["-e", ""]);
  assert.equal(gone.status, 0);
  return gone.pid;
}

test("jobs that reach the runner in the same instant each get a checkout of their own (F65)", { skip }, async () => {
  const { dir, start, cleanUp } = setUp();
  const rounds = 40;
  const jobs = 3;
  try {
    for (let r = 0; r < rounds; r += 1) mkdirSync(path.join(dir, `r-${r}`));
    const children = Array.from({ length: jobs }, () => {
      const child = start("-Mode", "race", "-Dir", dir, "-Count", jobs, "-Rounds", rounds);
      child.stdout.resume();
      return child;
    });
    const describe = () => children.map((child, i) => `#${i}(exit=${child.exitCode},sig=${child.signalCode},err=${child.stderrText.trim()})`).join("; ");
    const exits = children.map((child) => new Promise((resolve) => child.on("close", resolve)));
    const readyBy = deadline(60_000, "the jobs did not all start");
    while (readdirSync(dir).filter((name) => name.startsWith("ready-")).length < jobs) {
      readyBy();
      assert.ok(children.every((child) => child.exitCode === null), `a job stopped before it was ready: ${describe()}`);
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    const ticks = BigInt(Date.now() + 300) * 10000n + 621355968000000000n;
    writeFileSync(path.join(dir, "go.tmp"), `${ticks}\n`);
    renameSync(path.join(dir, "go.tmp"), path.join(dir, "go"));
    const results = () => readdirSync(dir).filter((name) => name.startsWith("result-"));
    const doneBy = deadline(120_000, "the jobs did not finish every round");
    while (results().length < jobs) {
      doneBy();
      assert.ok(children.every((child) => child.exitCode === null), `a job stopped before it had been through every round: ${describe()}`);
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    const taken = Array.from({ length: rounds }, () => []);
    for (const name of results()) {
      for (const line of readFileSync(path.join(dir, name), "utf8").replace(/\r/g, "").split("\n").filter(Boolean)) {
        const [round, slot] = line.split(" ").map(Number);
        taken[round].push(slot);
      }
    }
    writeFileSync(path.join(dir, "stop"), "");
    assert.deepEqual(await Promise.all(exits), Array(jobs).fill(0));
    const shared = taken.map((slots, round) => ({ round, slots: slots.sort() })).filter(({ slots }) => new Set(slots).size !== jobs || slots.length !== jobs);
    assert.deepEqual(shared, [], "rounds in which two jobs were handed the same checkout");
  } finally {
    await cleanUp();
  }
});

test("a checkout is free again the moment its job is gone, however the job ended, and never while it runs (F65)", { skip }, async () => {
  const { locks, start, cleanUp } = setUp();
  try {
    const first = take(start, locks, 2);
    assert.equal(await first.slot, 1);
    const second = take(start, locks, 2);
    assert.equal(await second.slot, 2, "a running job keeps its checkout to itself");
    await first.kill();
    assert.equal(existsSync(path.join(locks, "wt-1", "pid")), true, "a killed job leaves its marker behind");
    const third = take(start, locks, 2);
    assert.equal(await third.slot, 1, "the marker of a killed job does not keep the checkout");
    assert.equal(await second.finish(), 0);
    assert.equal(existsSync(path.join(locks, "wt-2")), false, "a job that finishes takes its marker with it");
    assert.equal(await third.finish(), 0);
  } finally {
    await cleanUp();
  }
});

test("jobs still sent by the old script keep their checkout until they are gone (F65)", { skip }, async () => {
  const { locks, start, cleanUp } = setUp();
  try {
    mark(locks, 1, process.pid);
    mark(locks, 2, deadPid());
    const job = take(start, locks, 2);
    assert.equal(await job.slot, 2, "an old-script job that is alive is left alone, a dead one is replaced");
    rmSync(path.join(locks, "wt-2"), { recursive: true });
    const theirs = mark(locks, 2, process.pid);
    assert.equal(await job.finish(), 0);
    assert.equal(existsSync(theirs), true, "a job only removes a marker that still names it");
    rmSync(path.join(locks, "wt-1"), { recursive: true });
    mark(locks, 1, process.pid, ["pid", "held"]);
    const reused = take(start, locks, 1);
    assert.equal(await reused.slot, 1, "a marker from a job that held the lock is stale once the lock is free, even if its pid is in use again");
    assert.equal(await reused.finish(), 0);
  } finally {
    await cleanUp();
  }
});

test("jobs that wait for a checkout get it in the order they came", { skip }, async () => {
  const { locks, start, cleanUp } = setUp();
  const line = path.join(locks, "wt-line");
  const waiting = async (count) => {
    const by = deadline(20_000, `there were never ${count} jobs in line`);
    while (!existsSync(line) || readdirSync(line).length !== count) {
      by();
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  };
  try {
    mkdirSync(line);
    const gone = path.join(line, "00000000000000000001-1");
    writeFileSync(gone, "1");
    const longAgo = new Date(Date.now() - 5 * 60_000);
    utimesSync(gone, longAgo, longAgo);
    const first = take(start, locks, 1);
    assert.equal(await first.slot, 1, "a job that left the line without a word does not hold it up");
    await waiting(0);
    const second = take(start, locks, 1);
    await waiting(1);
    const third = take(start, locks, 1);
    await waiting(2);
    const order = [];
    void second.slot.then(() => order.push("second"));
    void third.slot.then(() => order.push("third"));
    assert.equal(await first.finish(), 0);
    await second.slot;
    assert.deepEqual(order, ["second"]);
    assert.equal(await second.finish(), 0);
    await third.slot;
    assert.deepEqual(order, ["second", "third"]);
    assert.equal(await third.finish(), 0);
  } finally {
    await cleanUp();
  }
});

test("a release job gets the next checkout, one of each kind at a time, and nobody loses theirs", { skip }, async () => {
  const { locks, start, cleanUp } = setUp();
  const line = path.join(locks, "wt-line");
  const waiting = async (count) => {
    const by = deadline(20_000, `there were never ${count} jobs in line`);
    while (!existsSync(line) || readdirSync(line).length !== count) {
      by();
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  };
  try {
    const running = take(start, locks, 1);
    assert.equal(await running.slot, 1);
    await waiting(0);
    const order = [];
    const jobs = {};
    for (const [name, release] of [["ordinary", null], ["verify", "verify"], ["second verify", "verify"], ["build", "build"]]) {
      jobs[name] = take(start, locks, 1, release);
      void jobs[name].slot.then(() => order.push(name));
      await waiting(Object.keys(jobs).length);
    }
    assert.deepEqual(order, [], "the job that runs keeps its checkout");
    assert.equal(await running.finish(), 0);
    const expected = ["verify", "build", "ordinary", "second verify"];
    for (const [index, name] of expected.entries()) {
      await jobs[name].slot;
      assert.deepEqual(order, expected.slice(0, index + 1));
      assert.equal(await jobs[name].finish(), 0);
    }
    const next = take(start, locks, 1, "verify");
    assert.equal(await next.slot, 1);
    assert.equal(await next.finish(), 0);
  } finally {
    await cleanUp();
  }
});

test("a ticket whose job is gone gives way at once, however fresh it is", { skip }, async () => {
  const { locks, start, cleanUp } = setUp();
  const line = path.join(locks, "wt-line");
  try {
    mkdirSync(line);
    const pid = deadPid();
    writeFileSync(path.join(line, `00000000000000000001-${pid}`), `${pid}\n`);
    const job = take(start, locks, 1);
    assert.equal(await job.slot, 1);
    assert.equal(await job.finish(), 0);
    assert.deepEqual(readdirSync(line), []);
  } finally {
    await cleanUp();
  }
});

test("a stray file in the line is passed over instead of failing every job", { skip }, async () => {
  const { locks, start, cleanUp } = setUp();
  const line = path.join(locks, "wt-line");
  try {
    mkdirSync(line);
    for (const name of ["0", "00000000000000000001-tmp", "00000000000000000001-99999999999"]) writeFileSync(path.join(line, name), "");
    const job = take(start, locks, 1);
    assert.equal(await job.slot, 1);
    assert.equal(await job.finish(), 0);
  } finally {
    await cleanUp();
  }
});

test("a PowerShell that hangs or crashes at startup fails these tests fast on Windows and skips them elsewhere", () => {
  const ran = [];
  const fake = (result) => (file, args, options) => (ran.push(options.timeout), result);
  assert.deepEqual(probePwsh(fake({ status: 0 }), "win32"), { skip: false, broken: null });
  assert.match(probePwsh(fake({ status: null, error: { code: "ETIMEDOUT" } }), "win32").broken, /did not start within 20 s/);
  assert.match(probePwsh(fake({ status: 3221225477 }), "win32").broken, /exited with 3221225477/);
  assert.match(probePwsh(fake({ status: null, error: { code: "ENOENT" } }), "win32").skip, /not installed/);
  assert.match(probePwsh(fake({ status: 1 }), "darwin").skip, /needs PowerShell 7/);
  assert.ok(ran.every((ms) => ms === 20_000));
  assert.throws(deadline(-1, "the jobs did not all start"), /the jobs did not all start after 0 s/);
});
