import assert from "node:assert/strict";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { quoteWindowsCmdArg, resolveSpawnSpec, run } from "../../../scripts/heavy/heavy.mjs";

const exitWith = (code) => ["--", "node", "-e", `process.exit(${code})`];

test("the build cache is pruned after every queued job, also when the job fails", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-run-"));
  const saved = { dir: process.env.FUYU_HEAVY_DIR, slots: process.env.FUYU_HEAVY_SLOTS };
  process.env.FUYU_HEAVY_DIR = dir;
  process.env.FUYU_HEAVY_SLOTS = "1";
  try {
    let pruned = 0;
    const env = { ...process.env, FUYU_HEAVY: "", FUYU_HEAVY_REMOTE: "off" };
    assert.equal(run(exitWith(3), env, { afterJob: () => { pruned += 1; } }), 3);
    assert.equal(run(exitWith(0), env, { afterJob: () => { pruned += 1; } }), 0);
    assert.equal(pruned, 2);
  } finally {
    for (const [key, value] of [["FUYU_HEAVY_DIR", saved.dir], ["FUYU_HEAVY_SLOTS", saved.slots]]) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
    rmSync(dir, { recursive: true, force: true });
  }
});

test("a job nested inside another queued job leaves pruning to the outer one", () => {
  let pruned = 0;
  assert.equal(run(exitWith(0), { ...process.env, FUYU_HEAVY: "1" }, { afterJob: () => { pruned += 1; } }), 0);
  assert.equal(pruned, 0);
});

test("a re-runnable remote job aborted for silence is retried once, other jobs are not", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-run-"));
  const env = { FUYU_HEAVY_DIR: dir, FUYU_HEAVY: "" };
  const attempt = (label, codes) => {
    const calls = [];
    const logs = [];
    const code = run(["--label", label, "--", "node", "scripts/mq/land-check.mjs"], env, {
      afterJob: () => {}, room: () => true,
      log: (line) => logs.push(line),
      remote: () => { calls.push(label); return codes[calls.length - 1]; },
      hostOf: () => ({ host: "winrel-test", root: "C:/fuyu-runner", worktrees: 1, fallback: "fail" }),
    });
    return { code, calls: calls.length, logs };
  };
  try {
    const retried = attempt("verify", [124, 0]);
    assert.deepEqual([retried.code, retried.calls], [0, 2]);
    assert.ok(retried.logs.some((line) => line.includes("重试一次")));
    assert.deepEqual([attempt("verify", [124, 124]).code, attempt("verify", [124, 124]).calls], [124, 2]);
    assert.deepEqual([attempt("verify", [1]).code, attempt("verify", [1]).calls], [1, 1]);
    assert.deepEqual([attempt("test:changed", [124, 0]).code, attempt("test:changed", [124, 0]).calls], [124, 1]);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("cargo build commands without a target dir default to src/desktop/tauri/target/agents", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-run-"));
  const baseEnv = { FUYU_HEAVY_DIR: dir, FUYU_HEAVY_SLOTS: "1", FUYU_HEAVY: "", FUYU_HEAVY_REMOTE: "off" };
  try {
    for (const sub of ["build", "test", "check", "clippy", "run"]) {
      let spawnedEnv = null;
      const logs = [];
      const code = run(["--", "cargo", sub, "--manifest-path", "src/desktop/tauri/Cargo.toml"], baseEnv, {
        afterJob: () => {}, room: () => true,
        log: (line) => logs.push(line),
        spawn: (_cmd, _args, options) => {
          spawnedEnv = options.env;
          return { status: 0 };
        },
      });
      assert.equal(code, 0);
      assert.equal(spawnedEnv?.CARGO_TARGET_DIR, "src/desktop/tauri/target/agents");
      assert.equal(logs.some((line) => line.includes("src/desktop/tauri/target/agents")), true);
    }
    const isolated = path.join(dir, "wt-2", "src", "desktop", "tauri", "target");
    let isolatedEnv = null;
    const isolatedCode = run(["--", "cargo", "test", "--manifest-path", "src/desktop/tauri/Cargo.toml"], { ...baseEnv, FUYU_CARGO_TARGET_ROOT: isolated }, {
      afterJob: () => {}, room: () => true,
      log: () => {},
      spawn: (_cmd, _args, options) => {
        isolatedEnv = options.env;
        return { status: 0 };
      },
    });
    assert.equal(isolatedCode, 0);
    assert.equal(isolatedEnv?.CARGO_TARGET_DIR, path.join(isolated, "agents"));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("cargo commands that already specify a target dir keep it unchanged", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-run-"));
  const baseEnv = { FUYU_HEAVY_DIR: dir, FUYU_HEAVY_SLOTS: "1", FUYU_HEAVY: "", FUYU_HEAVY_REMOTE: "off" };
  try {
    let envFromVar = null;
    const logsFromVar = [];
    run(["--", "cargo", "test"], { ...baseEnv, CARGO_TARGET_DIR: "src/desktop/tauri/target/release" }, {
      afterJob: () => {}, room: () => true,
      log: (line) => logsFromVar.push(line),
      spawn: (_cmd, _args, options) => {
        envFromVar = options.env;
        return { status: 0 };
      },
    });
    assert.equal(envFromVar?.CARGO_TARGET_DIR, "src/desktop/tauri/target/release");
    assert.equal(logsFromVar.length, 0);

    let envFromFlag = null;
    const logsFromFlag = [];
    run(["--", "cargo", "test", "--target-dir", "src/desktop/tauri/target/release"], baseEnv, {
      afterJob: () => {}, room: () => true,
      log: (line) => logsFromFlag.push(line),
      spawn: (_cmd, _args, options) => {
        envFromFlag = options.env;
        return { status: 0 };
      },
    });
    assert.equal(envFromFlag?.CARGO_TARGET_DIR, undefined);
    assert.equal(logsFromFlag.length, 0);

    let envFromEqFlag = null;
    run(["--", "cargo", "+1.100.0", "clippy", "--target-dir=src/desktop/tauri/target/release"], baseEnv, {
      afterJob: () => {}, room: () => true,
      log: () => {},
      spawn: (_cmd, _args, options) => {
        envFromEqFlag = options.env;
        return { status: 0 };
      },
    });
    assert.equal(envFromEqFlag?.CARGO_TARGET_DIR, undefined);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("tauri build does not get the default agents target dir", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-run-"));
  const baseEnv = { FUYU_HEAVY_DIR: dir, FUYU_HEAVY_SLOTS: "1", FUYU_HEAVY: "", FUYU_HEAVY_REMOTE: "off" };
  try {
    for (const cmd of [["--", "tauri", "build"], ["--", "pnpm", "tauri", "build"]]) {
      let spawnedEnv = null;
      const logs = [];
      run(cmd, baseEnv, {
        afterJob: () => {}, room: () => true,
        log: (line) => logs.push(line),
        spawn: (_cmd, _args, options) => {
          spawnedEnv = options.env;
          return { status: 0 };
        },
      });
      assert.equal(spawnedEnv?.CARGO_TARGET_DIR, undefined);
      assert.equal(logs.length, 0);
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("resolveSpawnSpec runs native executables directly without cmd.exe and quotes cmd/bat scripts on Windows", () => {
  const exeSpec = resolveSpawnSpec(
    ["sh", "-c", 'node --test "tests/unit/foo.test.mjs"'],
    { ComSpec: "C:\\Windows\\System32\\cmd.exe" },
    "win32",
    () => "C:\\Program Files\\Git\\usr\\bin\\sh.exe",
  );
  assert.equal(exeSpec.file, "C:\\Program Files\\Git\\usr\\bin\\sh.exe");
  assert.deepEqual(exeSpec.args, ["-c", 'node --test "tests/unit/foo.test.mjs"']);
  assert.equal(exeSpec.options.shell, false);

  const cmdSpec = resolveSpawnSpec(
    ["pnpm", "test:regression", "agent sessions"],
    { ComSpec: "C:\\Windows\\System32\\cmd.exe" },
    "win32",
    () => "C:\\Program Files\\nodejs\\pnpm.cmd",
  );
  assert.equal(cmdSpec.file, "C:\\Windows\\System32\\cmd.exe");
  assert.equal(cmdSpec.options.shell, false);
  assert.equal(cmdSpec.options.windowsVerbatimArguments, true);
  assert.deepEqual(cmdSpec.args.slice(0, 3), ["/d", "/s", "/c"]);
  assert.equal(
    cmdSpec.args[3],
    `"${quoteWindowsCmdArg("C:\\Program Files\\nodejs\\pnpm.cmd")} test:regression "agent sessions""`,
  );

  const posixSpec = resolveSpawnSpec(["sh", "-c", "echo ok"], {}, "darwin");
  assert.deepEqual(posixSpec, { file: "sh", args: ["-c", "echo ok"], options: { shell: false } });
});

test("Windows heavy preserves sh -c quoted command without dropping into interactive node", { skip: process.platform !== "win32" }, () => {
  const gitSh = "C:\\Program Files\\Git\\usr\\bin\\sh.exe";
  if (!existsSync(gitSh)) return;
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-sh-c-"));
  try {
    const env = {
      ...process.env,
      PATH: `${path.dirname(gitSh)};${process.env.PATH ?? ""}`,
      FUYU_HEAVY_DIR: dir,
      FUYU_HEAVY_SLOTS: "1",
      FUYU_HEAVY: "",
      FUYU_HEAVY_REMOTE: "off",
    };
    const code = run(
      ["--", "sh", "-c", 'node -e "process.exit(process.argv[1] === \'hello world\' ? 0 : 9)" "hello world"'],
      env,
      { afterJob: () => {}, room: () => true, log: () => {} },
    );
    assert.equal(code, 0);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
