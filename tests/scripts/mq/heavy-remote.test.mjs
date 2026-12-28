import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { closeSync, existsSync, mkdirSync, mkdtempSync, openSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { pathToFileURL } from "node:url";
import { targetDir, TARGET_ROOT_ENV } from "../../../scripts/build/build-dirs.mjs";
import { run } from "../../../scripts/heavy/heavy.mjs";
import { DEFAULT_IDLE_TIMEOUT_SEC, followJob, forwardedEnv, isTestCommand, jobScript, psLiteral, pushCommit, pushLockPath, remoteConfig, remoteIdleTimeoutSec, snapshotCommit, trackingRefspecs } from "../../../scripts/heavy/remote.mjs";

const saved = (json) => () => JSON.stringify(json);

test("remote mode follows the saved host unless switched off for this run", () => {
  const read = saved({ host: "winrel", root: "D:\\runner\\", worktrees: 4 });
  if (process.platform === "win32") {
    assert.equal(remoteConfig({}, read), null, "the Windows runner never sends jobs on again");
    return;
  }
  assert.deepEqual(remoteConfig({}, read), { host: "winrel", root: "D:/runner", worktrees: 4, fallback: "fail" });
  assert.equal(remoteConfig({}, saved({ host: "winrel", fallback: "local" })).fallback, "local");
  assert.equal(remoteConfig({}, saved({ host: "winrel", fallback: "anything" })).fallback, "fail", "only an explicit local opts back into compiling here");
  assert.equal(remoteConfig({ FUYU_HEAVY_REMOTE: "off" }, read), null);
  assert.equal(remoteConfig({}, saved({ host: "winrel", enabled: false })), null);
  assert.equal(remoteConfig({ FUYU_HEAVY_REMOTE: "winrel" }, saved({ enabled: false }))?.host, "winrel", "naming a host for one run overrides a disabled config");
  assert.equal(remoteConfig({}, () => { throw new Error("missing"); }), null, "no config file means local");
});

test("tests stay on the remote when an agent switches it off, until the user lets them run here", () => {
  if (process.platform === "win32") return;
  const read = saved({ host: "winrel" });
  assert.equal(remoteConfig({ FUYU_HEAVY_REMOTE: "off" }, read, { tests: true })?.host, "winrel", "off alone keeps tests on the remote");
  assert.equal(remoteConfig({ FUYU_HEAVY_LOCAL_TESTS: "1" }, read, { tests: true }), null);
  assert.equal(remoteConfig({ FUYU_HEAVY_REMOTE: "off" }, saved({ host: "winrel", enabled: false }), { tests: true }), null, "a config the user turned off still means local");
  assert.equal(remoteConfig({ FUYU_HEAVY_LOCAL_TESTS: "1" }, read)?.host, "winrel", "letting tests run here does not bring builds back");
  for (const command of ["node scripts/regression/run-regression.mjs --jobs 3 settings", "node scripts/regression/test-changed.mjs --plan abc", "node --test tests/unit/a.test.mjs", "pnpm exec tsc -p tests/tsconfig.json", "pnpm check"]) {
    assert.equal(isTestCommand(command), true, command);
  }
  for (const command of ["node scripts/build/build-exe.mjs", "node scripts/mq/land-check.mjs", "cargo test", "node scripts/regression/test-changed.mjs --dry-run", "pnpm test:changed"]) {
    assert.equal(isTestCommand(command), false, command);
  }
});

test("an unreachable remote stops tests even when off is set, and points at the user", () => {
  if (process.platform === "win32") return;
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-remote-tests-"));
  const config = path.join(dir, "remote.json");
  writeFileSync(config, JSON.stringify({ host: "winrel" }));
  const env = { FUYU_HEAVY_DIR: dir, FUYU_HEAVY_SLOTS: "1", FUYU_HEAVY: "", FUYU_HEAVY_REMOTE: "off", FUYU_HEAVY_REMOTE_CONFIG: config };
  const spawned = [];
  const logs = [];
  try {
    const code = run(["--", "node", "scripts/regression/run-regression.mjs", "settings"], env, { spawn: (cmd) => { spawned.push(cmd); return { status: 0 }; }, afterJob: () => {}, room: () => true, log: (line) => logs.push(line), remote: () => null });
    assert.equal(code, 75);
    assert.deepEqual(spawned, [], "no browser opens on this machine");
    assert.match(logs.join("\n"), /用户同意了才加 FUYU_HEAVY_LOCAL_TESTS=1/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("a host or root that could break out of the ssh or PowerShell command is refused", () => {
  if (process.platform === "win32") return;
  assert.equal(remoteConfig({ FUYU_HEAVY_REMOTE: "winrel;rm -rf ~" }, saved({})), null);
  assert.equal(remoteConfig({}, saved({ host: "-oProxyCommand=x" })), null);
  assert.equal(remoteConfig({}, saved({ host: "-v" })), null, "a leading dash would be read as an ssh option");
  assert.equal(remoteConfig({}, saved({ host: "winrel", root: "C:/x'; Remove-Item C:/ #" })).root, "C:/fuyu-runner");
  assert.equal(remoteConfig({}, saved({ host: "winrel", worktrees: 999 })).worktrees, 3);
});

test("only FUYU_ settings travel, and never the ones that would send the job on again", () => {
  const env = { FUYU_WRITE_RUST_TYPES: "1", FUYU_HEAVY_BROWSERS: "4", FUYU_HEAVY: "1", FUYU_HEAVY_REMOTE: "winrel", FUYU_HEAVY_DIR: "/tmp/q", FUYU_HEAVY_RELEASE: "1", [TARGET_ROOT_ENV]: "/tmp/wt/src/desktop/tauri/target", PATH: "/usr/bin", CHROME_PATH: "/Applications/Chrome" };
  assert.deepEqual(forwardedEnv(env), { FUYU_WRITE_RUST_TYPES: "1", FUYU_HEAVY_BROWSERS: "4" });
});

test("targetDir uses the checkout-local target root when FUYU_CARGO_TARGET_ROOT is set (F69)", () => {
  const main = path.join("C:", "fuyu-runner", "repo");
  const checkoutTarget = path.join("C:", "fuyu-runner", "wt", "2", "src", "desktop", "tauri", "target");
  assert.equal(targetDir(main, "agents", {}), path.join(main, "src", "desktop", "tauri", "target", "agents"));
  assert.equal(targetDir(main, "", { [TARGET_ROOT_ENV]: checkoutTarget }), checkoutTarget);
  assert.equal(targetDir(main, "agents", { [TARGET_ROOT_ENV]: checkoutTarget }), path.join(checkoutTarget, "agents"));
  assert.equal(targetDir(main, "release", { [TARGET_ROOT_ENV]: ` ${checkoutTarget} ` }), path.join(checkoutTarget, "release"));
});

test("job parameters are one PowerShell string literal, whatever quotes the command holds", () => {
  assert.equal(psLiteral("it's"), "'it''s'");
  assert.equal(psLiteral("it\u2019s"), "'it\u2019\u2019s'", "PowerShell also ends a string at curly quotes");
  const script = jobScript({ argv: ["--", "node", "-e", "console.log('a’b')"] }, "exit 0");
  const literal = script.split("\n")[0].replace(/^\$p = ConvertFrom-Json /, "");
  assert.match(literal, /^'.*'$/);
  assert.equal(literal.slice(1, -1).replace(/(['\u2018\u2019\u201a\u201b])\1/g, "$1"), JSON.stringify({ argv: ["--", "node", "-e", "console.log('a’b')"] }));
});

test("packing the working tree takes untracked and unstaged files but leaves the real index alone", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-remote-"));
  const git = (...args) => execFileSync("git", args, { cwd: dir, encoding: "utf8" }).trim();
  try {
    git("init", "-q");
    git("config", "user.email", "t@example.com");
    git("config", "user.name", "t");
    writeFileSync(path.join(dir, ".gitignore"), "ignored.txt\n");
    writeFileSync(path.join(dir, "a.txt"), "one\n");
    git("add", ".");
    git("commit", "-qm", "base");
    const head = git("rev-parse", "HEAD");
    assert.deepEqual(snapshotCommit(dir), { sha: head, dirty: false });

    writeFileSync(path.join(dir, "a.txt"), "two\n");
    writeFileSync(path.join(dir, "new.txt"), "new\n");
    writeFileSync(path.join(dir, "ignored.txt"), "x\n");
    git("add", "a.txt");
    writeFileSync(path.join(dir, "a.txt"), "three\n");
    const staged = git("diff", "--cached", "--name-only");
    const status = git("status", "--porcelain");

    const { sha, dirty } = snapshotCommit(dir);
    assert.equal(dirty, true);
    assert.equal(git("rev-parse", `${sha}^`), head);
    assert.equal(git("show", `${sha}:a.txt`), "three", "the file as it is on disk, not as staged");
    assert.equal(git("show", `${sha}:new.txt`), "new");
    assert.throws(() => git("show", `${sha}:ignored.txt`), "ignored files stay home");
    assert.equal(git("diff", "--cached", "--name-only"), staged, "what another session staged is still staged");
    assert.equal(git("status", "--porcelain"), status);
    assert.equal(git("rev-parse", "HEAD"), head);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("heavy runs the job locally when the remote cannot take it, and only remotely when it can", () => {
  if (process.platform === "win32") return;
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-remote-run-"));
  const config = path.join(dir, "remote.json");
  writeFileSync(config, JSON.stringify({ host: "winrel" }));
  const env = { FUYU_HEAVY_DIR: dir, FUYU_HEAVY_SLOTS: "1", FUYU_HEAVY: "", FUYU_HEAVY_REMOTE_CONFIG: config };
  const spawned = [];
  const spawn = (cmd, args) => {
    spawned.push([cmd, ...args].join(" "));
    return { status: 0 };
  };
  try {
    assert.equal(run(["--", "cargo", "test"], env, { spawn, afterJob: () => {}, room: () => true, log: () => {}, remote: () => 5 }), 5);
    assert.deepEqual(spawned, [], "nothing compiles on this machine");
    assert.equal(run(["--", "cargo", "test"], env, { spawn, afterJob: () => {}, room: () => true, log: () => {}, remote: () => null }), 75);
    assert.deepEqual(spawned, [], "an unreachable remote fails instead of compiling on this machine");
    writeFileSync(config, JSON.stringify({ host: "winrel", fallback: "local" }));
    assert.equal(run(["--", "cargo", "test"], env, { spawn, afterJob: () => {}, room: () => true, log: () => {}, remote: () => null }), 0);
    assert.deepEqual(spawned, ["cargo test"], "fallback local sends an unreachable remote's job to the local queue");
    let asked = 0;
    run(["--", "cargo", "test"], { ...env, FUYU_HEAVY: "1" }, { spawn, afterJob: () => {}, room: () => true, log: () => {}, remote: () => { asked += 1; return 0; } });
    assert.equal(asked, 0, "a job already inside the queue is never sent on");
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

function fakeRemote(states, streams = []) {
  const clock = { t: 0 };
  const calls = { offsets: [], cancel: 0, waited: [], logs: [] };
  return {
    calls,
    options: {
      follow: async (offset) => {
        calls.offsets.push(offset);
        return streams.shift() ?? { code: 255, bytes: 0 };
      },
      status: async () => states.shift(),
      cancel: async () => {
        calls.cancel += 1;
      },
      wait: async (ms) => {
        calls.waited.push(ms);
        clock.t += ms;
      },
      now: () => clock.t,
      log: (line) => calls.logs.push(line),
      host: "winrel",
      where: "winrel:C:/fuyu-runner/out/x.log",
    },
  };
}

const running = { done: false, started: true, alive: true };
const finished = (code) => ({ done: true, code, started: true, alive: false });

test("a dropped connection mid-job resumes from the bytes this machine actually got and returns the job's exit code", async () => {
  const remote = fakeRemote([null, null, running, finished(3)], [{ code: 255, bytes: 120 }, { code: 255, bytes: 0 }, { code: 255, bytes: 0 }, { code: 0, bytes: 30 }]);
  assert.equal(await followJob(remote.options), 3);
  assert.deepEqual(remote.calls.offsets, [0, 120, 120, 120], "each reconnect asks for output from where this machine stopped receiving");
  assert.equal(remote.calls.logs.filter((line) => line.includes("连接断了")).length, 1, "the drop is reported once, not every retry");
  assert.ok(remote.calls.logs.some((line) => line.includes("重新连上")));
  assert.deepEqual(remote.calls.waited.slice(0, 2), [2000, 4000], "retries back off");
});

test("a finished job whose output was cut off is followed again before its exit code counts", async () => {
  const remote = fakeRemote([finished(0), finished(0)], [{ code: 255, bytes: 20 }, { code: 0, bytes: 60 }]);
  assert.equal(await followJob(remote.options), 0);
  assert.deepEqual(remote.calls.offsets, [0, 20]);
});

test("a remote unreachable for longer than the patience gives up and says where the log is", async () => {
  const remote = fakeRemote(new Array(50).fill(null));
  assert.equal(await followJob({ ...remote.options, patience: 60_000 }), 1);
  assert.ok(remote.calls.logs.at(-1).includes("winrel:C:/fuyu-runner/out/x.log"));
});

test("a job that stopped without an exit code fails instead of waiting forever", async () => {
  const remote = fakeRemote([{ done: false, started: true, alive: false }]);
  assert.equal(await followJob(remote.options), 1);
});

test("stopping on this machine cancels the remote job", async () => {
  const remote = fakeRemote([]);
  assert.equal(await followJob({ ...remote.options, stopped: () => true }), 130);
  assert.equal(remote.calls.cancel, 1);
});

function cleanGitEnv(extra = {}) {
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith("GIT_")));
  return { ...env, ...extra };
}

test("concurrent pushes of the same new commit to one repository all succeed", async () => {
  const root = mkdtempSync(path.join(tmpdir(), "heavy-push-race-"));
  const src = path.join(root, "src");
  const dst = path.join(root, "dst.git");
  const heavyDir = path.join(root, "heavy");
  const env = cleanGitEnv({ FUYU_HEAVY_DIR: heavyDir });
  const git = (cwd, ...args) => execFileSync("git", args, { cwd, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  const remoteUrl = pathToFileURL(path.resolve("scripts/heavy/remote.mjs")).href;
  const workerCode = `
    import { pushCommit } from ${JSON.stringify(remoteUrl)};
    const p = JSON.parse(process.argv[1]);
    const r = pushCommit({ cwd: p.cwd, remote: p.remote, sha: p.sha, ref: p.ref, receivePack: null, log: () => {} });
    if (r.status !== 0) {
      process.stderr.write(r.stderr || "push failed");
      process.exit(r.status ?? 1);
    }
  `;
  try {
    execFileSync("git", ["init", "-q", src], { env });
    git(src, "config", "user.email", "t@example.com");
    git(src, "config", "user.name", "t");
    writeFileSync(path.join(src, "a.txt"), "base\n");
    git(src, "add", ".");
    git(src, "commit", "-qm", "base");
    execFileSync("git", ["clone", "--quiet", "--bare", src, dst], { env });
    git(dst, "config", "transfer.unpackLimit", "1");

    for (let round = 0; round < 6; round += 1) {
      for (let f = 0; f < 4; f += 1) {
        writeFileSync(path.join(src, `f${f}.txt`), `round-${round}-${f}-${"x".repeat(2048)}\n`);
      }
      git(src, "add", ".");
      git(src, "commit", "-qm", `round-${round}`);
      const sha = git(src, "rev-parse", "HEAD");
      const results = await Promise.all(
        [0, 1, 2].map((i) => new Promise((resolve) => {
          const payload = JSON.stringify({ cwd: src, remote: dst, sha, ref: `refs/fuyu-jobs/r${round}-${i}` });
          const child = spawn(process.execPath, ["--input-type=module", "-e", workerCode, payload], { env, stdio: ["ignore", "ignore", "pipe"] });
          let stderr = "";
          child.stderr.on("data", (chunk) => { stderr += chunk; });
          child.on("close", (code) => resolve({ i, code, stderr: stderr.trim() }));
        })),
      );
      for (const res of results) {
        assert.equal(res.code, 0, `round ${round} worker ${res.i} failed: ${res.stderr}`);
        assert.equal(git(dst, "rev-parse", `refs/fuyu-jobs/r${round}-${res.i}`), sha);
      }
    }
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("pushCommit reclaims a stale lock left behind by an exited process and carries origin/main along", () => {
  const root = mkdtempSync(path.join(tmpdir(), "heavy-push-stale-"));
  const src = path.join(root, "src");
  const dst = path.join(root, "dst.git");
  const heavyDir = path.join(root, "heavy");
  const env = cleanGitEnv({ FUYU_HEAVY_DIR: heavyDir });
  const git = (cwd, ...args) => execFileSync("git", args, { cwd, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  try {
    execFileSync("git", ["init", "-q", src], { env });
    git(src, "config", "user.email", "t@example.com");
    git(src, "config", "user.name", "t");
    writeFileSync(path.join(src, "a.txt"), "base\n");
    git(src, "add", ".");
    git(src, "commit", "-qm", "base");
    execFileSync("git", ["clone", "--quiet", "--bare", src, dst], { env });
    const sha = git(src, "rev-parse", "HEAD");

    const lockPath = pushLockPath(dst, env);
    mkdirSync(lockPath, { recursive: true });
    writeFileSync(path.join(lockPath, "owner.json"), JSON.stringify({ pid: 999_999, token: "dead", since: Date.now() - 60_000 }));

    assert.deepEqual(trackingRefspecs(src), []);
    git(src, "update-ref", "refs/remotes/origin/main", sha);
    const res = pushCommit({ cwd: src, env, remote: dst, sha, ref: "refs/fuyu-jobs/stale-1", receivePack: null, isAlive: () => false, log: () => {}, alsoRefs: trackingRefspecs(src) });
    assert.equal(res.status, 0, res.stderr);
    assert.equal(git(dst, "rev-parse", "refs/fuyu-jobs/stale-1"), sha);
    assert.equal(git(dst, "rev-parse", "refs/remotes/origin/main"), sha);
    assert.equal(existsSync(lockPath), false);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("remoteIdleTimeoutSec reads env override, saved config, zero disable, and falls back to default", () => {
  assert.equal(remoteIdleTimeoutSec({}, () => "{}"), DEFAULT_IDLE_TIMEOUT_SEC);
  assert.equal(remoteIdleTimeoutSec({ FUYU_HEAVY_IDLE_TIMEOUT_SEC: "120" }, () => "{}"), 120);
  assert.equal(remoteIdleTimeoutSec({ FUYU_HEAVY_IDLE_TIMEOUT_SEC: "0" }, saved({ idleTimeoutSec: 90 })), 0);
  assert.equal(remoteIdleTimeoutSec({}, saved({ idleTimeoutSec: 300 })), 300);
  assert.equal(remoteIdleTimeoutSec({ FUYU_HEAVY_IDLE_TIMEOUT_SEC: "-5" }, saved({ idleTimeoutSec: 240 })), 240);
  assert.equal(remoteIdleTimeoutSec({ FUYU_HEAVY_IDLE_TIMEOUT_SEC: "abc" }, () => "bad"), DEFAULT_IDLE_TIMEOUT_SEC);
});

test("followJob cancels the remote job and returns 124 after idle-output timeout", async () => {
  const remote = fakeRemote([running, running], [{ code: 4, bytes: 0 }]);
  assert.equal(await followJob({ ...remote.options, idleTimeout: 5_000 }), 124);
  assert.equal(remote.calls.cancel, 1);
  assert.ok(remote.calls.logs.some((line) => line.includes("无输出")));

  const active = fakeRemote([running, running, finished(0)], [{ code: 255, bytes: 10 }, { code: 255, bytes: 10 }, { code: 0, bytes: 5 }]);
  assert.equal(await followJob({ ...active.options, idleTimeout: 1_500 }), 0);
  assert.equal(active.calls.cancel, 0);
});

test("remote-job.ps1 kills silent hung child after idleTimeoutSec and passes active output through", { skip: process.platform !== "win32" }, () => {
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-idle-ps1-"));
  try {
    const jobPs1 = readFileSync(path.resolve("scripts/heavy/remote-job.ps1"), "utf8");
    const fnStart = jobPs1.indexOf("function Get-LogSize");
    const fnEnd = jobPs1.indexOf("\n$code = 1", fnStart);
    const setupEnd = jobPs1.indexOf("$root = $p.root");
    assert.ok(setupEnd > 0 && fnStart > setupEnd && fnEnd > fnStart);
    const helpers = `${jobPs1.slice(0, setupEnd)}\n${jobPs1.slice(fnStart, fnEnd)}`;

    const runHarness = (harness, logFile) => {
      const fd = openSync(logFile, "w");
      try {
        return spawnSync("pwsh", ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", harness], {
          stdio: ["ignore", fd, fd],
          timeout: 15_000,
        });
      } finally {
        closeSync(fd);
      }
    };

    const silentScript = path.join(dir, "hang.mjs");
    writeFileSync(silentScript, "setTimeout(() => {}, 30000);\n");
    const silentLog = path.join(dir, "hang.log");
    const harnessHang = path.join(dir, "run-hang.ps1");
    writeFileSync(
      harnessHang,
      `${helpers}\n$code = Invoke-MonitoredNode ${psLiteral(silentScript)} @() ${psLiteral(dir)} ${psLiteral(silentLog)} 2\nexit $code\n`,
    );
    const hung = runHarness(harnessHang, silentLog);
    assert.equal(hung.status, 124, readFileSync(silentLog, "utf8"));
    assert.match(readFileSync(silentLog, "utf8"), /超过 2 秒无输出/);

    const chattyScript = path.join(dir, "chatty.mjs");
    writeFileSync(
      chattyScript,
      "let n = 0; const id = setInterval(() => { console.log('tick', ++n); if (n >= 5) { clearInterval(id); } }, 400);\n",
    );
    const chattyLog = path.join(dir, "chatty.log");
    const harnessChatty = path.join(dir, "run-chatty.ps1");
    writeFileSync(
      harnessChatty,
      `${helpers}\n$code = Invoke-MonitoredNode ${psLiteral(chattyScript)} @() ${psLiteral(dir)} ${psLiteral(chattyLog)} 2\nexit $code\n`,
    );
    const ok = runHarness(harnessChatty, chattyLog);
    assert.equal(ok.status, 0, readFileSync(chattyLog, "utf8"));
    assert.match(readFileSync(chattyLog, "utf8"), /tick 5/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
