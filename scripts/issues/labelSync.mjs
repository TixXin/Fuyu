import { execFileSync } from "node:child_process";
import { doneAt } from "../tasks/taskIssues.mjs";
import { readAll, tryGit } from "../tasks/taskRepo.mjs";
import { REPO, tasksByIssue } from "./issueFormat.mjs";
import { LABELS } from "./labelCatalog.mjs";
import { childrenIndex, desiredLabels, keepClaim, labelChanges } from "./issueLabels.mjs";

const FIELDS = "number,title,state,labels,closedByPullRequestsReferences";
const GH_TIMEOUT_MS = 30_000;
const THIS_REPO = /github\.com[:/]tixxin\/fuyu(\.git)?$/i;

function runGh(args) {
  return execFileSync("gh", [...args, "--repo", REPO], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"], timeout: GH_TIMEOUT_MS, windowsHide: true });
}

export function parseLabelArgs(argv) {
  const options = { dryRun: false, numbers: [], quiet: false, keepClaims: false };
  for (const arg of argv) {
    if (arg === "--dry-run") options.dryRun = true;
    else if (arg === "--quiet") options.quiet = true;
    else if (arg === "--keep-claims") options.keepClaims = true;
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

export function planChanges(issues, tasks, landed, { keepClaims = false } = {}) {
  const byIssue = tasksByIssue(tasks);
  const children = childrenIndex(tasks);
  return issues.map((issue) => {
    const computed = desiredLabels(issue, { tasks: byIssue.get(issue.number) ?? [], children, landed });
    const desired = keepClaims ? keepClaim(issue, computed) : computed;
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
  const plans = planChanges(loadIssues(gh, options.numbers), tasks, landed, options);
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

export function issueNumbersFor(tasks, ids) {
  const byId = new Map(tasks.map((task) => [task.fields.id, task]));
  const numbers = new Set();
  for (const id of ids) {
    const seen = new Set();
    for (let task = byId.get(id); task && !seen.has(task.fields.id); task = byId.get(task.fields.parent)) {
      seen.add(task.fields.id);
      const issue = Number(task.fields.issue);
      if (Number.isInteger(issue) && issue > 0) numbers.add(issue);
    }
  }
  return [...numbers].sort((a, b) => a - b);
}

export function syncTaskIssues(root, ids, { gh = runGh, log = console.log, env = process.env } = {}) {
  if (env.FUYU_ISSUE_LABELS === "0") return [];
  if (!THIS_REPO.test(tryGit(["remote", "get-url", "origin"], root) ?? "")) return [];
  const numbers = issueNumbersFor(readAll(root), ids.filter(Boolean));
  if (!numbers.length) return [];
  try {
    syncIssueLabels([...numbers.map(String), "--quiet"], { root, gh, log: (line) => log(`[labels] ${line}`) });
  } catch (error) {
    const reason = `${error?.stderr || error?.message || error}`.trim().split("\n")[0];
    console.warn(`[labels] 没能同步 issue ${numbers.map((n) => `#${n}`).join("、")} 的进度标签（${reason}）；稍后 pnpm issue labels ${numbers.join(" ")}`);
  }
  return numbers;
}
