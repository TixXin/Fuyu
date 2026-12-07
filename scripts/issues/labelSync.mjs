import { execFileSync } from "node:child_process";
import { doneAt } from "../tasks/taskIssues.mjs";
import { readAll, tryGit } from "../tasks/taskRepo.mjs";
import { REPO, tasksByIssue } from "./issueFormat.mjs";
import { LABELS } from "./labelCatalog.mjs";
import { childrenIndex, desiredLabels, labelChanges } from "./issueLabels.mjs";

const FIELDS = "number,title,state,labels,closedByPullRequestsReferences";

function runGh(args) {
  return execFileSync("gh", [...args, "--repo", REPO], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"] });
}

export function parseLabelArgs(argv) {
  const options = { dryRun: false, numbers: [], quiet: false };
  for (const arg of argv) {
    if (arg === "--dry-run") options.dryRun = true;
    else if (arg === "--quiet") options.quiet = true;
    else if (/^#?\d+$/.test(arg)) options.numbers.push(Number(arg.replace("#", "")));
    else throw new Error(`unknown argument: ${arg}`);
  }
  return options;
}

export function missingLabels(existing, catalog = LABELS) {
  const byName = new Map(existing.map((label) => [label.name, label]));
  return catalog.filter((label) => {
    const have = byName.get(label.name);
    return !have || have.color?.toLowerCase() !== label.color || (have.description ?? "") !== label.description;
  });
}

export function planChanges(issues, tasks, landed) {
  const byIssue = tasksByIssue(tasks);
  const children = childrenIndex(tasks);
  return issues.map((issue) => {
    const desired = desiredLabels(issue, { tasks: byIssue.get(issue.number) ?? [], children, landed });
    return { issue, desired, ...labelChanges(issue, desired) };
  });
}

export function changeLine({ issue, add, remove }) {
  const parts = [...add.map((name) => `+${name}`), ...remove.map((name) => `-${name}`)];
  return `#${issue.number} ${issue.title}：${parts.length ? parts.join(" ") : "不变"}`;
}

function ensureLabels(gh, dryRun, log) {
  const existing = JSON.parse(gh(["label", "list", "--limit", "500", "--json", "name,color,description"]));
  for (const label of missingLabels(existing)) {
    log(`${dryRun ? "将建" : "建"}标签 ${label.name}`);
    if (!dryRun) gh(["label", "create", label.name, "--color", label.color, "--description", label.description, "--force"]);
  }
}

function loadIssues(gh, numbers) {
  if (numbers.length) return numbers.map((number) => JSON.parse(gh(["issue", "view", String(number), "--json", FIELDS])));
  return JSON.parse(gh(["issue", "list", "--state", "open", "--limit", "1000", "--json", FIELDS]));
}

export function syncIssueLabels(argv, { root = process.cwd(), gh = runGh, log = console.log } = {}) {
  const options = parseLabelArgs(argv);
  tryGit(["fetch", "-q", "origin", "main"], root);
  const tasks = readAll(root);
  const landedCache = new Map();
  const landed = (id) => {
    if (!landedCache.has(id)) landedCache.set(id, doneAt(root, "origin/main", id));
    return landedCache.get(id);
  };
  ensureLabels(gh, options.dryRun, log);
  const plans = planChanges(loadIssues(gh, options.numbers), tasks, landed);
  let changed = 0;
  for (const plan of plans) {
    for (const warning of plan.desired.warnings) log(`注意：${warning}`);
    const dirty = plan.add.length || plan.remove.length;
    if (dirty || !options.quiet) log(changeLine(plan));
    if (!dirty) continue;
    changed += 1;
    if (options.dryRun) continue;
    const args = ["issue", "edit", String(plan.issue.number)];
    if (plan.add.length) args.push("--add-label", plan.add.join(","));
    if (plan.remove.length) args.push("--remove-label", plan.remove.join(","));
    gh(args);
  }
  log(`${options.dryRun ? "预览：" : ""}${plans.length} 个 issue，${changed} 个${options.dryRun ? "要改" : "改了"}标签`);
  return plans;
}
