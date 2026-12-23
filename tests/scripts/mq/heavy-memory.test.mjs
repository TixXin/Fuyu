import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readdirSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { acquireBrowsers } from "../../../scripts/heavy/browsers.mjs";
import { run } from "../../../scripts/heavy/heavy.mjs";
import { acquire, writeTicket } from "../../../scripts/heavy/queue.mjs";
import { classifyJob } from "../../../scripts/heavy/resources.mjs";
import { encodePlan } from "../../../scripts/regression/test-changed.mjs";

const NOW = Date.UTC(2026, 11, 23);
const MINUTE = 60_000;
const BUDGET = { cpuBudget: 18, ramBudgetGB: 48, minFreeRamGB: 8 };
const stop = () => {
  throw new Error("still waiting");
};

function inScratch(body) {
  const dir = mkdtempSync(path.join(os.tmpdir(), "heavy-memory-"));
  try {
    return body(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

const pagesJob = (jobs) => classifyJob(["node", "scripts/regression/run-regression.mjs", "--jobs", String(jobs)]);
const changedJob = (plan) => classifyJob(["node", "scripts/regression/test-changed.mjs", "--plan", encodePlan({ lint: [], tests: [], pages: [], rust: null, ...plan })]);
const pages = (count) => Array.from({ length: count }, (_, index) => `p${index}.html`);

test("regression pages book at least the memory their browsers were measured to use", () => {
  for (const [jobs, measuredGB] of [[1, 2.1], [3, 5.4], [6, 9.2]]) {
    const { ramGB } = pagesJob(jobs);
    assert.ok(ramGB >= measuredGB && ramGB < measuredGB * 1.5, `${jobs} browsers book ${ramGB} GB, measured ${measuredGB} GB`);
  }
  assert.ok(pagesJob(6).cpu > pagesJob(1).cpu);
});

test("test:changed books the browsers its pages will open, with or without a Rust part", () => {
  const one = pagesJob(1);
  const { cpu, ramGB } = changedJob({ pages: pages(1) });
  assert.deepEqual({ cpu, ramGB }, { cpu: one.cpu, ramGB: one.ramGB });
  assert.ok(changedJob({ pages: pages(40) }).ramGB > ramGB);
  const rustOnly = changedJob({ rust: ["island::"] });
  assert.equal(changedJob({ rust: ["island::"], pages: pages(1) }).ramGB, rustOnly.ramGB, "the steps run one after another");
  assert.ok(changedJob({ rust: ["island::"], pages: pages(40) }).ramGB >= changedJob({ pages: pages(40) }).ramGB);
});

test("pages inside a queued test:changed share the machine-wide browser limit", () => inScratch((dir) => {
  const other = acquireBrowsers({ label: "other", want: 3, dir, cap: 5, freeRam: () => 64, sleep: stop, log: () => {} });
  const env = { ...process.env, FUYU_HEAVY: "1", FUYU_HEAVY_DIR: dir, FUYU_HEAVY_BROWSERS: "4" };
  const seen = [];
  const spawn = (file, args) => {
    seen.push(args.at(args.indexOf("--jobs") + 1), readdirSync(path.join(dir, "browsers")).length);
    return { status: 3 };
  };
  const code = run(["--label", "test:regression", "--", "node", "scripts/regression/run-regression.mjs", "--jobs", "6"], env, { spawn, log: () => {} });
  assert.equal(code, 3);
  assert.deepEqual(seen, ["1", 4]);
  assert.equal(readdirSync(path.join(dir, "browsers")).length, 3);
  other.release();
}));

test("low commit memory holds back the next job until something ends, never the first", () => inScratch((dir) => {
  const notes = [];
  const base = { dir, budget: BUDGET, freeRam: () => 30, sleep: stop, log: (line) => notes.push(line), now: () => NOW };
  const cost = { cpu: 2, ramGB: 1.5 };
  const first = acquire({ ...base, cost, label: "first", freeCommit: () => 1, now: () => NOW - 5 * MINUTE });
  assert.throws(() => acquire({ ...base, cost, label: "second", freeCommit: () => 7 }), /still waiting/);
  assert.match(notes.at(-1), /可提交内存 7\.0 GB 低于底线 8 GB/);
  acquire({ ...base, cost, label: "enough", freeCommit: () => 9 })();
  acquire({ ...base, cost, label: "unknown", freeCommit: () => null })();
  first();
}));

test("commit memory a waiting release build needs is not given to later jobs or browsers", () => inScratch((dir) => {
  const start = { dir, freeRam: () => 30, sleep: stop, log: () => {} };
  const base = { ...start, budget: BUDGET, freeCommit: () => 13, now: () => NOW, cost: { cpu: 2, ramGB: 1.5 } };
  const running = acquire({ ...base, label: "running", now: () => NOW - 5 * MINUTE });
  const open = acquireBrowsers({ ...start, label: "open", cap: 10, want: 1, now: () => NOW - 5 * MINUTE });
  mkdirSync(path.join(dir, "queue"), { recursive: true });
  const ticket = writeTicket(path.join(dir, "queue"), { pid: process.pid, label: "build:exe", since: NOW, release: true, cpu: 8, ramGB: 6 });
  const later = { ...start, label: "later", cap: 10, want: 2, minFreeGB: 8, freeCommit: () => 13, now: () => NOW };
  assert.throws(() => acquire({ ...base, label: "small" }), /still waiting/);
  assert.throws(() => acquireBrowsers(later), /still waiting/);
  rmSync(path.join(dir, "queue", ticket));
  acquire({ ...base, label: "small" })();
  acquireBrowsers(later).release();
  open.release();
  running();
}));

test("a job that has just started counts with the memory it is still going to take", () => inScratch((dir) => {
  const base = { dir, budget: BUDGET, freeRam: () => 30, freeCommit: () => 16, sleep: stop, log: () => {}, cost: { cpu: 7, ramGB: 10 } };
  const first = acquire({ ...base, label: "first", now: () => NOW });
  assert.throws(() => acquire({ ...base, label: "at once", now: () => NOW + 1000 }), /still waiting/);
  acquire({ ...base, label: "later", now: () => NOW + 2 * MINUTE })();
  first();
}));

test("browsers wait for commit memory while others are open, and one always opens on an idle machine", () => inScratch((dir) => {
  const notes = [];
  const base = { dir, cap: 10, freeRam: () => 30, minFreeGB: 8, sleep: stop, log: (line) => notes.push(line) };
  const first = acquireBrowsers({ ...base, label: "first", want: 6, freeCommit: () => 2, now: () => NOW });
  assert.equal(first.granted, 1);
  const later = { ...base, now: () => NOW + 2 * MINUTE };
  assert.throws(() => acquireBrowsers({ ...later, label: "second", want: 6, freeCommit: () => 7 }), /still waiting/);
  assert.match(notes.at(-1), /可提交内存 7\.0 GB 低于底线 8 GB/);
  const third = acquireBrowsers({ ...later, label: "third", want: 6, freeCommit: () => 13 });
  assert.equal(third.granted, 3);
  third.release();
  first.release();
}));

test("open browsers count against the memory budget once, not again for the job that opened them", async () => {
  const { browserRuns } = await import("../../../scripts/heavy/browsers.mjs");
  inScratch((dir) => {
    const open = acquireBrowsers({ label: "test:regression", want: 6, dir, cap: 10, freeRam: () => 64, sleep: stop, log: () => {} });
    const jobs = [{ label: "test:changed", cwd: process.cwd() }];
    assert.deepEqual(browserRuns(dir).map(({ count, ramGB }) => [count, ramGB]), [[6, pagesJob(6).ramGB]]);
    assert.deepEqual(browserRuns(dir, jobs), []);
    const base = { dir, budget: { ...BUDGET, ramBudgetGB: 14 }, freeRam: () => 30, sleep: stop, log: () => {}, browsers: (held) => browserRuns(dir, held) };
    const first = acquire({ ...base, label: "small", cost: { cpu: 2, ramGB: 1.5 } });
    assert.throws(() => acquire({ ...base, label: "build", cost: { cpu: 6, ramGB: 4 } }), /still waiting/);
    open.release();
    acquire({ ...base, label: "build", cost: { cpu: 6, ramGB: 4 } })();
    first();
  });
});
