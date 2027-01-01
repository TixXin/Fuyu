import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  classifyFlakyRuns,
  DEFAULT_TARGETS,
  formatSummaryMarkdown,
  parseTapResults,
  runFlakyDetection,
} from "../../../scripts/ci/detect-flaky-tests.mjs";
import {
  DEFAULT_PAGE_TOTAL_TIMEOUT_MS,
  PageTimeoutError,
  readPageTotalTimeoutMs,
  runPagesWithTimeout,
  withPageTotalTimeout,
} from "../../../scripts/regression/page-timeout.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");

function parseWorkflowJobs(yamlText) {
  const lines = yamlText.split(/\r?\n/);
  let inJobs = false;
  let current = null;
  const jobs = [];
  for (const line of lines) {
    if (/^jobs:\s*$/.test(line)) {
      inJobs = true;
      continue;
    }
    if (inJobs && /^\S/.test(line) && !line.startsWith("#")) {
      inJobs = false;
      current = null;
      continue;
    }
    if (!inJobs) continue;
    const jobMatch = line.match(/^  ([A-Za-z0-9_-]+):\s*$/);
    if (jobMatch) {
      current = { name: jobMatch[1], timeoutMinutes: null };
      jobs.push(current);
      continue;
    }
    if (current) {
      const timeoutMatch = line.match(/^    timeout-minutes:\s*(\d+)\s*$/);
      if (timeoutMatch) current.timeoutMinutes = Number(timeoutMatch[1]);
    }
  }
  return jobs;
}

const LONGER_LIMITS = { "release-macos.yml": 150, "release-next.yml": 150, "release-next-page.yml/macos": 90, "ci.yml/next": 90 };

test("every GitHub Actions workflow job sets a positive timeout-minutes within its limit, 60 minutes by default", () => {
  const workflowsDir = path.join(ROOT, ".github/workflows");
  const files = readdirSync(workflowsDir).filter((name) => name.endsWith(".yml") || name.endsWith(".yaml")).sort();
  assert.ok(files.includes("nightly-flaky.yml"));
  for (const file of files) {
    const jobs = parseWorkflowJobs(readFileSync(path.join(workflowsDir, file), "utf8"));
    assert.ok(jobs.length > 0, `${file} should declare at least one job`);
    for (const job of jobs) {
      const limit = LONGER_LIMITS[`${file}/${job.name}`] ?? LONGER_LIMITS[file] ?? 60;
      assert.ok(
        Number.isInteger(job.timeoutMinutes) && job.timeoutMinutes > 0 && job.timeoutMinutes <= limit,
        `${file} job "${job.name}" must set timeout-minutes between 1 and ${limit} (got ${job.timeoutMinutes})`,
      );
    }
  }
});

test("node:test scripts configure a default --test-timeout", () => {
  const pkg = JSON.parse(readFileSync(path.join(ROOT, "package.json"), "utf8"));
  assert.match(pkg.scripts.test, /--test-timeout=\d+/);
  const testChanged = readFileSync(path.join(ROOT, "scripts/regression/test-changed.mjs"), "utf8");
  assert.match(testChanged, /--test-timeout=\d+/);
});

test("regression page total timeout rejects stuck pages and restarts the session for remaining pages", async () => {
  assert.equal(DEFAULT_PAGE_TOTAL_TIMEOUT_MS, 180_000);
  assert.equal(readPageTotalTimeoutMs({}), 180_000);
  assert.equal(readPageTotalTimeoutMs({ REGRESSION_PAGE_TIMEOUT_MS: "45000" }), 45_000);
  assert.equal(readPageTotalTimeoutMs({ REGRESSION_PAGE_TIMEOUT_MS: "0" }), 180_000);

  await assert.rejects(
    () => withPageTotalTimeout("hung.html", () => new Promise(() => {}), 50),
    (error) => error instanceof PageTimeoutError && error.page === "hung.html" && error.timeoutMs === 50,
  );

  const queue = ["ok-1.html", "hung.html", "ok-2.html"];
  let sessionsOpened = 0;
  const results = [];
  const failed = await runPagesWithTimeout({
    queue,
    timeoutMs: 60,
    withSession: async (use) => {
      sessionsOpened += 1;
      await use({ id: sessionsOpened });
    },
    runOne: async (session, page) => {
      if (page === "hung.html") return new Promise(() => {});
      return { passed: true, lines: [`✓ ${page} (session ${session.id})`] };
    },
    onResult: (result) => results.push(result),
  });

  assert.equal(failed, 1);
  assert.equal(sessionsOpened, 2);
  assert.equal(results.length, 3);
  assert.match(results[0].lines[0], /ok-1\.html \(session 1\)/);
  assert.match(results[1].lines[0], /hung\.html.*timed out/);
  assert.match(results[2].lines[0], /ok-2\.html \(session 2\)/);
});

test("detect-flaky-tests parses TAP, detects intermittent failures across 5 runs, and formats markdown summary", () => {
  const sampleTap = [
    "TAP version 13",
    "# Subtest: tests/unit/example.test.mjs",
    "    ok 1 - stable test",
    "    not ok 2 - flaky test",
    "    ok 3 - skipped test # SKIP",
    "    1..3",
    "not ok 1 - tests/unit/example.test.mjs",
    "1..1",
  ].join("\n");
  const parsed = parseTapResults(sampleTap);
  assert.equal(parsed.get("tests/unit/example.test.mjs > stable test"), true);
  assert.equal(parsed.get("tests/unit/example.test.mjs > flaky test"), false);
  assert.equal(parsed.has("tests/unit/example.test.mjs > skipped test"), false);

  const report = classifyFlakyRuns([
    { run: 1, exitCode: 0, results: new Map([["a", true], ["b", true]]) },
    { run: 2, exitCode: 1, results: new Map([["a", true], ["b", false]]) },
  ]);
  assert.equal(report.flaky.length, 1);
  assert.equal(report.flaky[0].name, "b");
  const md = formatSummaryMarkdown(report, { sha: "abcdef1234567890", date: "2026-12-08" });
  assert.match(md, /Flaky Tests/);
  assert.match(md, /`b`/);
  assert.match(md, /1\/2/);

  const dir = mkdtempSync(path.join(tmpdir(), "fuyu-flaky-"));
  try {
    const counterFile = path.join(dir, "count.txt");
    const fakeTest = path.join(dir, "sample.test.mjs");
    writeFileSync(fakeTest, `
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import test from "node:test";
const counter = ${JSON.stringify(counterFile)};
test("always passes", () => { assert.equal(1, 1); });
test("flaky on even runs", () => {
  const n = existsSync(counter) ? Number(readFileSync(counter, "utf8")) + 1 : 1;
  writeFileSync(counter, String(n));
  assert.equal(n % 2, 1);
});
test("always fails", () => { assert.equal(1, 2); });
`);
    const live = runFlakyDetection({ runs: 5, timeoutMs: 30_000, targets: [fakeTest], cwd: dir, log: () => {} });
    assert.equal(live.runs, 5);
    assert.equal(live.stablePasses, 1);
    assert.equal(live.flaky.length, 1);
    assert.match(live.flaky[0].name, /flaky on even runs/);
    assert.deepEqual(live.flaky[0].passRuns, [1, 3, 5]);
    assert.deepEqual(live.flaky[0].failRuns, [2, 4]);
    assert.equal(live.consistentFailures.length, 1);
    assert.match(live.consistentFailures[0].name, /always fails/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("flaky detection finds nested tests by pattern and says why a run could not start", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "flaky-start-"));
  try {
    mkdirSync(path.join(dir, "tests/unit/deep"), { recursive: true });
    writeFileSync(path.join(dir, "tests/unit/deep/a.test.mjs"), 'import test from "node:test";\ntest("nested one", () => {});\n');
    const found = runFlakyDetection({ runs: 1, timeoutMs: 30_000, targets: [DEFAULT_TARGETS[0]], cwd: dir, log: () => {} });
    assert.equal(found.stablePasses, 1);
    assert.deepEqual(found.erroredRuns, []);
    const blocked = runFlakyDetection({ runs: 1, cwd: dir, log: () => {}, spawn: () => ({ status: null, stdout: null, stderr: null, error: new Error("spawnSync node ENAMETOOLONG") }) });
    assert.match(formatSummaryMarkdown(blocked), /Run #1 exited with code 1: spawnSync node ENAMETOOLONG/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
