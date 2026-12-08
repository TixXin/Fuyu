import { spawnSync } from "node:child_process";
import { appendFileSync, readdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export const DEFAULT_FLAKY_RUNS = 5;
export const DEFAULT_TEST_TIMEOUT_MS = 120_000;
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

export function collectTestFiles(dirs, root = ROOT) {
  const files = [];
  for (const rel of dirs) {
    const abs = path.resolve(root, rel);
    for (const entry of readdirSync(abs, { withFileTypes: true, recursive: true })) {
      if (!entry.isFile() || !entry.name.endsWith(".test.mjs")) continue;
      const full = path.join(entry.parentPath ?? entry.path, entry.name);
      files.push(path.relative(root, full).split(path.sep).join("/"));
    }
  }
  return files.sort();
}

export function parseTapResults(tapText) {
  const results = new Map();
  const subtests = new Map();
  const hadChildAtDepth = new Map();
  const lines = String(tapText ?? "").split(/\r?\n/);

  for (const line of lines) {
    const subMatch = line.match(/^( *)# Subtest: (.+)$/);
    if (subMatch) {
      const depth = subMatch[1].length;
      for (const key of [...subtests.keys()]) {
        if (key >= depth) subtests.delete(key);
      }
      for (const key of [...hadChildAtDepth.keys()]) {
        if (key >= depth) hadChildAtDepth.delete(key);
      }
      subtests.set(depth, subMatch[2].trim());
      continue;
    }

    const resMatch = line.match(/^( *)(not )?ok \d+(?: - (.*))?$/);
    if (!resMatch) continue;
    const depth = resMatch[1].length;
    const ok = !resMatch[2];
    const rawName = (resMatch[3] ?? "").trim();
    const isSkipped = /# (SKIP|TODO)\b/i.test(rawName);
    const hasChildren = [...hadChildAtDepth.keys()].some((d) => d > depth);

    for (const key of [...hadChildAtDepth.keys()]) {
      if (key > depth) hadChildAtDepth.delete(key);
    }
    hadChildAtDepth.set(depth, true);

    if (isSkipped || hasChildren) continue;

    const cleanName = rawName.replace(/\s+#\s+.*$/, "").trim();
    const ancestors = [...subtests.entries()]
      .filter(([d]) => d < depth)
      .sort(([a], [b]) => a - b)
      .map(([, label]) => label);
    const fullName = [...ancestors, cleanName || subtests.get(depth) || "unnamed"].join(" > ");
    const prev = results.get(fullName);
    results.set(fullName, prev === undefined ? ok : prev && ok);
  }

  return results;
}

export function classifyFlakyRuns(runRecords) {
  const stats = new Map();
  const erroredRuns = [];

  for (const record of runRecords) {
    let sawFailure = false;
    for (const [name, ok] of record.results.entries()) {
      const entry = stats.get(name) ?? { name, passRuns: [], failRuns: [] };
      if (ok) entry.passRuns.push(record.run);
      else {
        entry.failRuns.push(record.run);
        sawFailure = true;
      }
      stats.set(name, entry);
    }
    if (record.exitCode !== 0 && !sawFailure) {
      erroredRuns.push({ run: record.run, exitCode: record.exitCode });
    }
  }

  const flaky = [];
  const consistentFailures = [];
  let stablePasses = 0;

  for (const entry of stats.values()) {
    if (entry.passRuns.length > 0 && entry.failRuns.length > 0) {
      flaky.push(entry);
    } else if (entry.failRuns.length > 0) {
      consistentFailures.push(entry);
    } else if (entry.passRuns.length > 0) {
      stablePasses += 1;
    }
  }

  flaky.sort((a, b) => b.failRuns.length - a.failRuns.length || a.name.localeCompare(b.name));
  consistentFailures.sort((a, b) => a.name.localeCompare(b.name));

  return {
    runs: runRecords.length,
    totalTests: stats.size,
    stablePasses,
    flaky,
    consistentFailures,
    erroredRuns,
  };
}

export function formatSummaryMarkdown(report, { sha = "", runUrl = "", date = new Date().toISOString().slice(0, 10) } = {}) {
  const lines = [
    `## Nightly Flaky Test Report (${date})`,
    "",
    `- Runs: **${report.runs}**`,
    `- Total tests observed: **${report.totalTests}** (stable passes: ${report.stablePasses}, flaky: **${report.flaky.length}**, consistent failures: **${report.consistentFailures.length}**)`,
  ];
  if (sha) lines.push(`- Commit: \`${sha.slice(0, 12)}\``);
  if (runUrl) lines.push(`- Workflow run: ${runUrl}`);
  lines.push("");

  if (report.flaky.length === 0 && report.consistentFailures.length === 0 && report.erroredRuns.length === 0) {
    lines.push("No flaky tests or failures detected across all runs.");
    return `${lines.join("\n")}\n`;
  }

  if (report.flaky.length > 0) {
    lines.push("### Flaky Tests (passed in some runs, failed in others)", "");
    lines.push("| Test | Passed | Failed runs |", "|---|---:|---|");
    for (const item of report.flaky) {
      const total = item.passRuns.length + item.failRuns.length;
      lines.push(`| \`${item.name.replaceAll("|", "\\|")}\` | ${item.passRuns.length}/${total} | ${item.failRuns.join(", ")} |`);
    }
    lines.push("");
  }

  if (report.consistentFailures.length > 0) {
    lines.push("### Consistent Failures (failed in every run)", "");
    for (const item of report.consistentFailures) {
      lines.push(`- \`${item.name}\` (failed runs: ${item.failRuns.join(", ")})`);
    }
    lines.push("");
  }

  if (report.erroredRuns.length > 0) {
    lines.push("### Errored Runs Without Parsed Failures", "");
    for (const item of report.erroredRuns) {
      lines.push(`- Run #${item.run} exited with code ${item.exitCode}`);
    }
    lines.push("");
  }

  return `${lines.join("\n")}\n`;
}

export function runFlakyDetection({
  runs = DEFAULT_FLAKY_RUNS,
  timeoutMs = DEFAULT_TEST_TIMEOUT_MS,
  files = collectTestFiles(["tests/unit", "tests/scripts"]),
  cwd = ROOT,
  log = console.log,
} = {}) {
  const env = { ...process.env };
  delete env.NODE_TEST_CONTEXT;
  const records = [];
  for (let i = 1; i <= runs; i += 1) {
    log(`[flaky] run ${i}/${runs} (${files.length} test files, timeout=${timeoutMs}ms)...`);
    const proc = spawnSync(
      process.execPath,
      ["--test", `--test-timeout=${timeoutMs}`, "--test-reporter=tap", ...files],
      { cwd, env, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 },
    );
    const results = parseTapResults(proc.stdout);
    const failedCount = [...results.values()].filter((ok) => !ok).length;
    log(`[flaky] run ${i}/${runs} done: exit=${proc.status ?? 1}, parsed=${results.size}, failed=${failedCount}`);
    records.push({ run: i, exitCode: proc.status ?? 1, results });
  }
  return classifyFlakyRuns(records);
}

function parseCliArgs(argv) {
  const options = {
    runs: DEFAULT_FLAKY_RUNS,
    timeoutMs: DEFAULT_TEST_TIMEOUT_MS,
    targets: [],
    issue: null,
    failOnFlaky: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--runs") options.runs = Math.max(1, Number(argv[++i]) || DEFAULT_FLAKY_RUNS);
    else if (arg === "--timeout") options.timeoutMs = Math.max(1000, Number(argv[++i]) || DEFAULT_TEST_TIMEOUT_MS);
    else if (arg === "--issue") options.issue = argv[++i] ?? null;
    else if (arg === "--fail-on-flaky") options.failOnFlaky = true;
    else if (arg === "--target") options.targets.push(argv[++i]);
    else if (!arg.startsWith("--")) options.targets.push(arg);
  }
  return options;
}

function main() {
  const options = parseCliArgs(process.argv.slice(2));
  const files = options.targets.length > 0 ? options.targets : collectTestFiles(["tests/unit", "tests/scripts"]);
  const report = runFlakyDetection({ runs: options.runs, timeoutMs: options.timeoutMs, files });
  const runUrl = process.env.GITHUB_SERVER_URL && process.env.GITHUB_REPOSITORY && process.env.GITHUB_RUN_ID
    ? `${process.env.GITHUB_SERVER_URL}/${process.env.GITHUB_REPOSITORY}/actions/runs/${process.env.GITHUB_RUN_ID}`
    : "";
  const markdown = formatSummaryMarkdown(report, { sha: process.env.GITHUB_SHA ?? "", runUrl });

  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, markdown, "utf8");
  }
  console.log(`\n${markdown}`);

  if (report.flaky.length > 0) {
    const names = report.flaky.map((item) => item.name).slice(0, 5).join("; ");
    console.log(`::warning title=Flaky tests detected::${report.flaky.length} flaky test(s): ${names}`);
    if (options.issue) {
      spawnSync("gh", ["issue", "comment", String(options.issue), "--body", markdown], { cwd: ROOT, stdio: "inherit" });
    }
  }

  if (report.consistentFailures.length > 0 || report.erroredRuns.length > 0 || (options.failOnFlaky && report.flaky.length > 0)) {
    process.exitCode = 1;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main();
}
