import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { ramBrowserLimit } from "../../../scripts/heavy/browsers.mjs";
import { run } from "../../../scripts/heavy/heavy.mjs";
import { acquire, canRunWeighted, starvedAhead } from "../../../scripts/heavy/queue.mjs";
import { jobScript, remoteConfig } from "../../../scripts/heavy/remote.mjs";
import { classifyJob, evaluateHybridRoute, hostBudget, tryClaimMacLightSlot } from "../../../scripts/heavy/resources.mjs";
import { encodePlan } from "../../../scripts/regression/test-changed.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO = path.resolve(HERE, "../../..");

test("classifyJob separates rust heavy, regression, js-light, and js-medium workloads", () => {
  assert.deepEqual(classifyJob(["node", "scripts/build/build-exe.mjs"]), {
    tier: "rust-release",
    pool: "rust",
    cpu: 8,
    ramGB: 6,
    localEligible: false,
  });
  assert.equal(classifyJob(["cargo", "test", "--lib"]).pool, "rust");
  assert.equal(classifyJob(["cargo", "test", "--lib"]).localEligible, false);
  assert.equal(classifyJob(["node", "scripts/mq/land-check.mjs"]).pool, "rust");
  assert.equal(classifyJob(["node", "scripts/regression/run-regression.mjs", "--jobs", "6"]).pool, "light");
  assert.equal(classifyJob(["node", "scripts/regression/run-regression.mjs", "--jobs", "6"]).localEligible, false);

  const smallPlan = encodePlan({ lint: [["", ["a.ts"]]], tests: ["tests/unit/a.test.mjs"], pages: [], rust: null });
  assert.equal(classifyJob(["node", "scripts/regression/test-changed.mjs", "--plan", smallPlan]).localEligible, true);
  assert.equal(classifyJob(["node", "scripts/regression/test-changed.mjs", "--plan", smallPlan]).pool, "light");

  const rustPlan = encodePlan({ lint: [], tests: [], pages: [], rust: ["island::"] });
  assert.equal(classifyJob(["node", "scripts/regression/test-changed.mjs", "--plan", rustPlan]).pool, "rust");
  assert.equal(classifyJob(["node", "scripts/regression/test-changed.mjs", "--plan", rustPlan]).localEligible, false);

  const pagePlan = encodePlan({ lint: [], tests: [], pages: ["island/island.html"], rust: null });
  assert.equal(classifyJob(["node", "scripts/regression/test-changed.mjs", "--plan", pagePlan]).pool, "light");
  assert.equal(classifyJob(["node", "scripts/regression/test-changed.mjs", "--plan", pagePlan]).localEligible, false);

  const bigTestsPlan = encodePlan({ lint: [], tests: Array.from({ length: 25 }, (_, i) => `t${i}.test.mjs`), pages: [], rust: null });
  assert.equal(classifyJob(["node", "scripts/regression/test-changed.mjs", "--plan", bigTestsPlan]).localEligible, false);
  assert.equal(classifyJob(["pnpm", "exec", "eslint", "scripts/a.mjs"]).localEligible, true);
  assert.equal(classifyJob(["node", "--test", "tests/scripts/check/check-doc-index.test.mjs"]).localEligible, true);
  assert.equal(classifyJob(["node", "--test", "tests/scripts/**/*.test.mjs"]).localEligible, false);
});

test("hostBudget reserves OS headroom on both 20-thread/64GB Windows and 10-core/24GB Mac", () => {
  assert.deepEqual(hostBudget({ cpus: 20, totalRamGB: 64, env: {} }), {
    cpuBudget: 18,
    ramBudgetGB: 48,
    minFreeRamGB: 8,
  });
  assert.deepEqual(hostBudget({ cpus: 10, totalRamGB: 24, env: {} }), {
    cpuBudget: 8,
    ramBudgetGB: 18,
    minFreeRamGB: 4,
  });
  assert.deepEqual(hostBudget({ cpus: 20, totalRamGB: 64, env: { FUYU_HEAVY_CPU_BUDGET: "12", FUYU_HEAVY_RAM_BUDGET_GB: "32", FUYU_HEAVY_MIN_FREE_RAM_GB: "10" } }), {
    cpuBudget: 12,
    ramBudgetGB: 32,
    minFreeRamGB: 10,
  });
});

test("canRunWeighted admits concurrent light jobs within CPU/RAM budget and blocks below free-RAM floor", () => {
  const held = [{ cpu: 6, ramGB: 4 }, { cpu: 6, ramGB: 4 }];
  assert.equal(canRunWeighted({ cpuBudget: 18, ramBudgetGB: 48, minFreeRamGB: 8, held, needCpu: 2, needRamGB: 1.5, freeRamGB: 30 }), true);
  assert.equal(canRunWeighted({ cpuBudget: 18, ramBudgetGB: 48, minFreeRamGB: 8, held, needCpu: 8, needRamGB: 6, freeRamGB: 30 }), false);
  assert.equal(canRunWeighted({ cpuBudget: 18, ramBudgetGB: 48, minFreeRamGB: 8, held, needCpu: 2, needRamGB: 1.5, freeRamGB: 5 }), false);
  assert.equal(canRunWeighted({ cpuBudget: 18, ramBudgetGB: 48, minFreeRamGB: 8, held: [], needCpu: 8, needRamGB: 6, freeRamGB: 2 }), true);
  assert.equal(ramBrowserLimit(36, 4), 21);
  assert.equal(ramBrowserLimit(5, 4), 1);
});

test("weighted acquire allows multiple light jobs concurrently while respecting free RAM", () => {
  const dir = mkdtempSync(path.join(os.tmpdir(), "heavy-weighted-"));
  try {
    const budget = { cpuBudget: 18, ramBudgetGB: 48, minFreeRamGB: 8 };
    const r1 = acquire({ label: "verify", dir, budget, cost: { cpu: 6, ramGB: 4 }, freeRam: () => 30, pid: process.pid, log: () => {} });
    const r2 = acquire({ label: "test-1", dir, budget, cost: { cpu: 2, ramGB: 1.5 }, freeRam: () => 30, pid: process.pid, log: () => {} });
    const r3 = acquire({ label: "test-2", dir, budget, cost: { cpu: 2, ramGB: 1.5 }, freeRam: () => 30, pid: process.pid, log: () => {} });
    r1();
    r2();
    r3();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("a job that has waited five minutes keeps room for itself against later small jobs", () => {
  const minute = 60 * 1000;
  const now = 60 * minute;
  const big = { label: "build:exe", lane: "target:release", targetRoot: "a", cpu: 8, ramGB: 6, since: now - 6 * minute };
  const held = [{ cpu: 6, ramGB: 4 }];
  assert.equal(starvedAhead({ earlier: [{ ...big, since: now - minute }], held, now }), null);
  assert.equal(starvedAhead({ earlier: [big], held, now }), big);
  assert.equal(starvedAhead({ earlier: [big], held: [{ ...big }], now }), null);

  const dir = mkdtempSync(path.join(os.tmpdir(), "heavy-starved-"));
  try {
    const budget = { cpuBudget: 16, ramBudgetGB: 48, minFreeRamGB: 8 };
    const base = { dir, budget, freeRam: () => 30, pid: process.pid, log: () => {}, now: () => now };
    const releaseHeld = acquire({ ...base, label: "running", cost: { cpu: 6, ramGB: 4 } });
    mkdirSync(path.join(dir, "queue"), { recursive: true });
    writeFileSync(path.join(dir, "queue", "000000000000001-1.json"), JSON.stringify({ ...big, pid: process.pid }));
    const stop = () => { throw new Error("still waiting"); };
    assert.throws(() => acquire({ ...base, label: "small", cost: { cpu: 3, ramGB: 2 }, sleep: stop }), /still waiting/);
    acquire({ ...base, label: "tiny", cost: { cpu: 2, ramGB: 1.5 }, sleep: stop })();
    releaseHeld();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("evaluateHybridRoute only sends light JS to Mac E-cores when memory pressure is normal and load is low", () => {
  const lightCmd = ["node", "--test", "tests/scripts/check/check-doc-index.test.mjs"];
  const rustCmd = ["cargo", "test"];
  const hybrid = { host: "winrel", mode: "hybrid", maxLocalLoad: 5, maxLocalJobs: 2 };
  assert.equal(evaluateHybridRoute({ command: lightCmd, config: hybrid, platform: "darwin", health: { pressure: 1, load1m: 2.4 }, localLightHeld: 0 }).target, "mac-local");
  assert.equal(evaluateHybridRoute({ command: lightCmd, config: hybrid, platform: "darwin", health: { pressure: 2, load1m: 2.4 }, localLightHeld: 0 }).target, "remote");
  assert.equal(evaluateHybridRoute({ command: lightCmd, config: hybrid, platform: "darwin", health: { pressure: 1, load1m: 5.5 }, localLightHeld: 0 }).target, "remote");
  assert.equal(evaluateHybridRoute({ command: lightCmd, config: hybrid, platform: "darwin", health: { pressure: 1, load1m: 1.0 }, localLightHeld: 2 }).target, "remote");
  assert.equal(evaluateHybridRoute({ command: rustCmd, config: hybrid, platform: "darwin", health: { pressure: 1, load1m: 1.0 }, localLightHeld: 0 }).target, "remote");
  assert.equal(evaluateHybridRoute({ command: lightCmd, config: { host: "winrel" }, platform: "darwin", health: { pressure: 1, load1m: 1.0 }, localLightHeld: 0 }).target, "remote");
});

test("tryClaimMacLightSlot caps concurrent local light runs without blocking", () => {
  const dir = mkdtempSync(path.join(os.tmpdir(), "heavy-mac-light-"));
  try {
    const first = tryClaimMacLightSlot({ dir, maxJobs: 2, pid: process.pid });
    const second = tryClaimMacLightSlot({ dir, maxJobs: 2, pid: process.pid });
    const third = tryClaimMacLightSlot({ dir, maxJobs: 2, pid: process.pid });
    assert.ok(first);
    assert.ok(second);
    assert.equal(third, null);
    first();
    const fourth = tryClaimMacLightSlot({ dir, maxJobs: 2, pid: process.pid });
    assert.ok(fourth);
    second();
    fourth();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("jobScript strips UTF-8 BOM from concatenated PowerShell scripts and remoteConfig preserves optional pool fields", () => {
  const built = jobScript({ step: "run" }, "\uFEFF$ErrorActionPreference = 'Stop'\n\uFEFFexit 0");
  assert.equal(built.includes("\uFEFF"), false);
  for (const name of ["remote-job.ps1", "remote-lock.ps1", "remote-target.ps1"]) {
    const bytes = readFileSync(path.join(REPO, "scripts/heavy", name));
    assert.equal(bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf, false, `${name} must not start with UTF-8 BOM`);
  }
  if (process.platform === "win32") return;
  const cfg = remoteConfig({}, () => JSON.stringify({ host: "winrel", worktrees: 3, lightWorktrees: 4, mode: "hybrid", maxLocalLoad: 5, maxLocalJobs: 2 }));
  assert.deepEqual(cfg, {
    host: "winrel",
    root: "C:/fuyu-runner",
    worktrees: 3,
    fallback: "fail",
    lightWorktrees: 4,
    mode: "hybrid",
    maxLocalLoad: 5,
    maxLocalJobs: 2,
  });
});

test("heavy hybrid mode runs light tests locally on healthy Mac and routes to remote when pressure is elevated", () => {
  if (process.platform !== "darwin") return;
  const dir = mkdtempSync(path.join(os.tmpdir(), "heavy-hybrid-run-"));
  const config = path.join(dir, "remote.json");
  const env = { FUYU_HEAVY_DIR: dir, FUYU_HEAVY: "", FUYU_HEAVY_REMOTE_CONFIG: config };
  try {
    writeFileSync(config, JSON.stringify({ host: "winrel", mode: "hybrid", maxLocalLoad: 5, maxLocalJobs: 2 }));
    const spawned = [];
    let remoteCalls = 0;
    const spawn = (file, args) => {
      spawned.push([file, ...args]);
      return { status: 0 };
    };
    const remote = () => {
      remoteCalls += 1;
      return 0;
    };
    const codeHealthy = run(["--", "node", "--test", "tests/scripts/check/check-doc-index.test.mjs"], env, {
      spawn,
      remote,
      afterJob: () => {},
      log: () => {},
      macHealth: { pressure: 1, load1m: 2.0 },
    });
    assert.equal(codeHealthy, 0);
    assert.equal(remoteCalls, 0);
    assert.equal(spawned.length, 1);

    const codeBusy = run(["--", "node", "--test", "tests/scripts/check/check-doc-index.test.mjs"], env, {
      spawn,
      remote,
      afterJob: () => {},
      log: () => {},
      macHealth: { pressure: 2, load1m: 2.0 },
    });
    assert.equal(codeBusy, 0);
    assert.equal(remoteCalls, 1);
    assert.equal(spawned.length, 1);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("checks and single-package cargo jobs book less than a build of the whole workspace", () => {
  const cost = (...command) => {
    const { tier, cpu, ramGB } = classifyJob(command);
    return [tier, cpu, ramGB];
  };
  const small = ["rust-check", 3, 3];
  const full = ["rust-dev", 6, 4];
  assert.deepEqual(cost("cargo", "check", "--manifest-path", "src/desktop/tauri/Cargo.toml", "--tests"), small);
  assert.deepEqual(cost("cargo", "test", "--manifest-path", "x/Cargo.toml", "-p", "fuyu-kernel", "sync"), small);
  assert.deepEqual(cost("cargo", "+1.100.0", "check"), small);
  assert.deepEqual(cost("cargo", "check", "--workspace", "--all-targets"), full);
  assert.deepEqual(cost("cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"), full);
  assert.deepEqual(cost("cargo", "test", "--lib", "--", "-p"), full);
  assert.equal(cost("cargo", "build", "-p", "fuyu-kernel", "--release")[0], "rust-release");
});
