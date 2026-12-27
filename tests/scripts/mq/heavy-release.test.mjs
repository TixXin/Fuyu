import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { acquireBrowsers } from "../../../scripts/heavy/browsers.mjs";
import { parseArgs, run } from "../../../scripts/heavy/heavy.mjs";
import { acquire, readTickets, starvedAhead, writeTicket } from "../../../scripts/heavy/queue.mjs";
import { claimRelease, RELEASE_ENV, releaseJob, releaseKind, startedByRelease } from "../../../scripts/heavy/releasePass.mjs";
import { remoteArgs } from "../../../scripts/release/windows-remote.mjs";

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const NOW = Date.UTC(2026, 11, 22);
const MINUTE = 60_000;
const BUDGET = { cpuBudget: 16, ramBudgetGB: 48, minFreeRamGB: 8 };
const stop = () => {
  throw new Error("still waiting");
};

function inScratch(body) {
  const dir = mkdtempSync(path.join(os.tmpdir(), "heavy-release-"));
  try {
    return body(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function waiting(dir, queue, ticket) {
  mkdirSync(path.join(dir, queue), { recursive: true });
  const name = writeTicket(path.join(dir, queue), { pid: process.pid, since: NOW - MINUTE, ...ticket });
  return () => rmSync(path.join(dir, queue, name));
}

test("the commands the release flow runs are the ones that can go first", () => {
  const { scripts } = JSON.parse(readFileSync(path.join(REPO, "package.json"), "utf8"));
  const command = (name) => parseArgs(scripts[name].split(" ").slice(2)).command;
  assert.equal(releaseKind(command("verify")), "verify");
  assert.equal(releaseKind(command("build:exe")), "build");
  assert.equal(releaseKind(command("test:regression")), "regression");
  assert.equal(releaseKind(parseArgs(remoteArgs({ root: "C:/r" }, "1.2.3")).command), "build");
  assert.equal(releaseKind(["cargo", "test"]), null);
  assert.equal(releaseKind(["node", "scripts/regression/test-changed.mjs"]), null);
});

test("only a job below a running release command counts as one, on both systems", () => {
  const under = (...commands) => startedByRelease({ start: commands.length, list: () => commands.map((command, index) => `${index + 1} ${index} ${command}`).join("\r\n") });
  assert.equal(under("/sbin/launchd", "node scripts/release/open-pr.mjs --body /tmp/b.md", "sh -c node scripts/mq/mq.mjs", "node scripts/heavy/heavy.mjs"), true);
  assert.equal(under("cmd.exe", String.raw`"C:\Program Files\nodejs\node.exe"  scripts/release/release.mjs --local`, "node heavy.mjs"), true);
  assert.equal(under(String.raw`"C:\Program Files\PowerShell\7\pwsh.exe" -NoProfile -File "C:/fuyu-runner\out\mfx1a2-4242.ps1"`, "node heavy.mjs"), true);
  assert.equal(under("zsh -c FUYU_HEAVY_RELEASE=1 pnpm verify; node scripts/release/open-pr.mjs", "node heavy.mjs"), false);
  assert.equal(under("node scripts/release/open-pr.mjs.bak", "node heavy.mjs"), false);
  assert.equal(under("node scripts/release/share-card.mjs", "node heavy.mjs"), false);
  assert.equal(under(String.raw`pwsh -File C:\r\out\mfx1a2-4242.ps1`, "node heavy.mjs", "node --test", "node heavy.mjs"), false, "a job is not proof for what runs inside it");
  assert.equal(startedByRelease({ list: stop }), null);
});

test("the real process list tells a release command from any other", () => inScratch((dir) => {
  const flow = path.join(dir, "scripts", "release");
  mkdirSync(flow, { recursive: true });
  const check = path.join(dir, "check.mjs");
  writeFileSync(check, `import { processList, startedByRelease } from ${JSON.stringify(pathToFileURL(path.join(REPO, "scripts/heavy/releasePass.mjs")).href)};\nconst above = /^\\s*${process.pid}\\s/;\nconsole.log(startedByRelease({ list: () => processList().split("\\n").filter((line) => !above.test(line)).join("\\n") }));\n`);
  const starter = `import { spawnSync } from "node:child_process";\nspawnSync(process.execPath, ["check.mjs"], { stdio: "inherit" });\n`;
  writeFileSync(path.join(flow, "open-pr.mjs"), starter);
  copyFileSync(path.join(flow, "open-pr.mjs"), path.join(flow, "other.mjs"));
  const said = (script) => spawnSync(process.execPath, [`scripts/release/${script}`], { cwd: dir, encoding: "utf8" }).stdout.trim();
  assert.equal(said("open-pr.mjs"), "true");
  assert.equal(said("other.mjs"), "false");
}));

test("setting the mark by hand changes nothing and says so", () => {
  const lines = [];
  const log = (line) => lines.push(line);
  const verify = ["node", "scripts/mq/land-check.mjs"];
  assert.equal(releaseJob(verify, { [RELEASE_ENV]: "1" }, { proven: () => false, log }), null);
  assert.match(lines.join("\n"), /只在 pnpm release:open 和 pnpm release 里生效/);
  assert.equal(releaseJob(verify, { [RELEASE_ENV]: "1" }, { proven: () => null, log }), null);
  assert.match(lines.at(-1), /查不到这台机器的进程列表/, "a lookup that failed is not called a forged mark");
  assert.equal(releaseJob(verify, {}, { proven: stop, log }), null);
  assert.equal(releaseJob(verify, { [RELEASE_ENV]: "1" }, { proven: () => true, log }), "verify");
});

test("a release job overtakes everyone who waits, also in the queue older scripts read", () => inScratch((dir) => {
  waiting(dir, "queue", { label: "early", lane: "a", since: NOW - 60 * MINUTE });
  const base = { dir, slots: 1, sleep: stop, log: () => {}, now: () => NOW };
  assert.throws(() => acquire({ ...base, label: "ordinary" }), /still waiting/);
  acquire({ ...base, label: "verify", release: true })();
  waiting(dir, "queue", { label: "first release", release: true });
  assert.throws(() => acquire({ ...base, label: "second release", release: true }), /still waiting/, "release jobs keep their own order");
}));

test("while a release job waits for room, a later small job may not take it", () => inScratch((dir) => {
  const notes = [];
  const base = { dir, budget: BUDGET, freeRam: () => 30, sleep: stop, log: (line) => notes.push(line), now: () => NOW };
  const small = { ...base, label: "small", cost: { cpu: 2, ramGB: 1.5 } };
  const running = acquire({ ...base, label: "running", cost: { cpu: 10, ramGB: 8 } });
  const left = waiting(dir, "queue", { label: "build:exe", release: true, cpu: 8, ramGB: 6 });
  assert.throws(() => acquire(small), /still waiting/);
  assert.match(notes.at(-1), /发版的 build:exe 在等，空出来的先留给它/);
  running();
  acquire(small)();
  left();
}));

test("room that running jobs give back is kept until the release job fits", () => inScratch((dir) => {
  const base = { dir, budget: BUDGET, freeRam: () => 30, log: () => {}, now: () => NOW };
  const small = { ...base, label: "small", cost: { cpu: 4, ramGB: 2 }, sleep: stop };
  const running = [6, 6, 4].map((cpu, index) => acquire({ ...base, label: `running ${index}`, cost: { cpu, ramGB: 4 } }));
  let polls = 0;
  const release = acquire({
    ...base,
    label: "build:exe",
    release: true,
    cost: { cpu: 10, ramGB: 6 },
    sleep: () => {
      assert.throws(() => acquire(small), /still waiting/);
      running[polls]();
      polls += 1;
    },
  });
  assert.equal(polls, 2, "the third job is left running");
  assert.throws(() => acquire(small), /still waiting/);
  release();
  acquire(small)();
  running[2]();
}));

test("a ticket nobody refreshes any more gives way, even if its process id is in use again", () => inScratch((dir) => {
  const longAgo = new Date(Date.now() - 2 * MINUTE);
  const abandon = (queue) => {
    waiting(dir, queue, { label: "killed", release: true, cpu: 16, ramGB: 6 });
    for (const name of readdirSync(path.join(dir, queue))) utimesSync(path.join(dir, queue, name), longAgo, longAgo);
  };
  abandon("queue");
  acquire({ dir, budget: BUDGET, label: "ordinary", freeRam: () => 30, sleep: stop, log: () => {}, now: () => NOW })();
  abandon("browser-queue");
  acquireBrowsers({ dir, cap: 2, want: 1, label: "pages", freeRam: () => 64, sleep: stop, log: () => {}, now: () => NOW }).release();
  const old = path.join(dir, "queue", "000000000000001-1.json");
  writeFileSync(old, JSON.stringify({ pid: process.pid, label: "old script", since: 1 }));
  utimesSync(old, longAgo, longAgo);
  assert.throws(() => acquire({ dir, slots: 1, label: "ordinary", sleep: stop, log: () => {}, now: () => NOW }), /still waiting/, "older scripts never refresh theirs");
}));

test("a job that waits keeps its ticket fresh and gets its place back if someone cleared it", () => inScratch((dir) => {
  const queue = path.join(dir, "queue");
  const base = { dir, slots: 1, log: () => {}, now: () => NOW };
  const running = acquire({ ...base, label: "running" });
  const longAgo = new Date(Date.now() - 2 * MINUTE);
  const seen = [];
  acquire({
    ...base,
    label: "waits",
    release: true,
    sleep: () => {
      const tickets = readTickets(queue);
      seen.push(tickets.map((entry) => entry.label).join());
      const file = path.join(queue, tickets[0].name);
      if (seen.length === 1) utimesSync(file, longAgo, longAgo);
      if (seen.length === 2) rmSync(file);
      if (seen.length === 3) running();
    },
  })();
  assert.deepEqual(seen, ["waits", "waits", "waits"]);
  assert.deepEqual(readdirSync(queue), []);
}));

test("scripts that only keep room after five minutes keep it for a release job from the start", () => inScratch((dir) => {
  const base = { dir, budget: BUDGET, freeRam: () => 30, log: () => {}, now: () => NOW };
  const running = acquire({ ...base, label: "running", cost: { cpu: 10, ramGB: 8 } });
  const kept = [];
  acquire({
    ...base,
    label: "build:exe",
    release: true,
    cost: { cpu: 8, ramGB: 6 },
    sleep: () => {
      kept.push(starvedAhead({ earlier: readTickets(path.join(dir, "queue")), held: [], now: NOW })?.label);
      running();
    },
  })();
  assert.deepEqual(kept, ["build:exe"]);
}));

test("at most one release job of each kind goes first, and a dead one gives its place back", () => inScratch((dir) => {
  const first = claimRelease({ dir, kind: "verify", label: "verify" });
  assert.ok(first);
  assert.equal(claimRelease({ dir, kind: "verify", label: "verify" }), null);
  const build = claimRelease({ dir, kind: "build", label: "build:exe" });
  assert.ok(build);
  assert.ok(claimRelease({ dir, kind: "verify", label: "verify", isAlive: () => false }), "the holder is gone");
  first();
  build();
}));

test("a second release round waits like everyone else, and the mark does not reach the job itself", () => inScratch((dir) => {
  const env = { ...process.env, FUYU_HEAVY: "", FUYU_HEAVY_REMOTE: "off", FUYU_HEAVY_LOCAL_TESTS: "1", FUYU_HEAVY_DIR: dir, FUYU_HEAVY_SLOTS: "2", FUYU_HEAVY_MAX_LOAD: "off", [RELEASE_ENV]: "1" };
  const lines = [];
  const seen = [];
  const options = { afterJob: () => {}, room: () => true, releaseOf: () => "verify", log: (line) => lines.push(line) };
  const start = (spawn) => run(["--label", "verify", "--", "node", "x.mjs"], env, { ...options, spawn });
  const code = start((file, args, { env: jobEnv }) => {
    seen.push(jobEnv[RELEASE_ENV]);
    return { status: start(() => ({ status: 7 })) };
  });
  assert.equal(code, 7);
  assert.deepEqual(seen, [undefined]);
  assert.deepEqual(lines.filter((line) => line.includes("发版")).map((line) => line.includes("排在最前面")), [true, false]);
  start(() => ({ status: 0 }));
  assert.match(lines.at(-1), /排在最前面/, "the place is free again after the round");
}));

test("regression pages of a release collect their browsers for a few minutes, then take what there is", () => inScratch((dir) => {
  let clock = NOW;
  const base = { dir, cap: 5, freeRam: () => 64, log: () => {}, now: () => clock };
  const other = acquireBrowsers({ ...base, label: "other", want: 3, sleep: stop });
  waiting(dir, "browser-queue", { label: "early" });
  const pages = acquireBrowsers({
    ...base,
    label: "pages",
    want: 4,
    release: true,
    sleep: () => {
      assert.throws(() => acquireBrowsers({ ...base, label: "late", want: 1, sleep: stop }), /still waiting/);
      clock += MINUTE;
    },
  });
  assert.equal(pages.granted, 2);
  assert.equal(clock, NOW + 3 * MINUTE);
  pages.release();
  let polls = 0;
  const full = acquireBrowsers({
    ...base,
    label: "pages",
    want: 4,
    release: true,
    sleep: () => {
      polls += 1;
      other.release();
    },
  });
  assert.deepEqual([full.granted, polls], [4, 1]);
  full.release();
}));
